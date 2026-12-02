//! 文件分析编排 (Sprint 2, Claude.md §3.5 / §7.3)。
//!
//! 把 scanner 入库的元数据变成可用结论：
//! 1. **去重**：大小预筛选（SQL 侧）→ SHA-256（流式）→ 分组入库；
//! 2. **哈希复用**：同一文件身份（dev/ino，退化到路径）且 size+mtime 未变时
//!    直接复用历史哈希——这就是 MVP 的“增量”：重跑分析或再次扫描同一目录
//!    不重新计算哈希，而不是重扫时跳过未变化子树；
//! 3. **清理候选**：内置规则命中（缓存/临时/安装包/开发目录）→ 重复副本 →
//!    大文件，一个文件只出一条候选（先到先得，优先级即声明顺序）。
//!
//! 分析只读文件内容、只写分析表，不动用户文件（写操作留给 Sprint 3 执行器）。

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use database::analysis_store::{self, CandidateSpec};
use rusqlite::Connection;
use thiserror::Error;

/// 大文件候选默认阈值：256 MiB（F05 Top 列表配合 min_size 可自定）。
pub const DEFAULT_LARGE_THRESHOLD: i64 = 256 * 1024 * 1024;
/// 参与去重的最小文件字节数（太小没有回收价值，也避免碎 IO）。
pub const DEFAULT_MIN_DUP_SIZE: i64 = 64;

#[derive(Debug, Clone)]
pub struct AnalysisOptions {
    pub min_dup_size: i64,
    pub large_threshold: i64,
}

impl Default for AnalysisOptions {
    fn default() -> Self {
        Self {
            min_dup_size: DEFAULT_MIN_DUP_SIZE,
            large_threshold: DEFAULT_LARGE_THRESHOLD,
        }
    }
}

/// 一次分析的汇总结果（FFI/CLI 展示用）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnalysisSummary {
    /// 本轮实际读文件计算的哈希数。
    pub files_hashed: u64,
    /// 复用历史哈希的文件数（增量效果指标）。
    pub hashes_reused: u64,
    /// 哈希失败数（文件消失/权限），不中断分析。
    pub hash_errors: u64,
    pub duplicate_groups: u64,
    /// 非保留副本数。
    pub duplicate_copies: u64,
    pub wasted_bytes: i64,
    pub rule_candidates: u64,
    pub duplicate_candidates: u64,
    pub large_candidates: u64,
    pub candidates_total: u64,
    pub candidates_bytes: i64,
}

#[derive(Debug, Error)]
pub enum AnalysisError {
    #[error("scan task not found: {0}")]
    NotFound(String),
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
}

/// 对已完成的扫描任务跑完整分析（哈希 → 重复组 → 清理候选）。
/// 幂等：重复执行先清旧结果，哈希则尽量复用。
pub fn run_analysis(
    conn: &mut Connection,
    task_id: &str,
    opts: &AnalysisOptions,
) -> Result<AnalysisSummary, AnalysisError> {
    let now = now_ms();
    if database::scan_store::fetch_scan_task(conn, task_id)?.is_none() {
        return Err(AnalysisError::NotFound(task_id.to_string()));
    }
    let mut s = AnalysisSummary::default();

    // ---- 1. 哈希：大小预筛选 + 跨扫描/重跑复用 ----
    let candidates = analysis_store::dedup_candidate_files(conn, task_id, opts.min_dup_size)?;
    let mut hashed: Vec<duplicate::HashedEntry> = Vec::new();
    for f in candidates {
        let hash = match analysis_store::reusable_hash(
            conn,
            duplicate::ALGORITHM,
            f.size_bytes,
            f.modified_at,
            f.device_id.as_deref(),
            f.file_id.as_deref(),
            &f.path,
        )? {
            Some(h) => {
                s.hashes_reused += 1;
                h
            }
            None => match duplicate::sha256_file(Path::new(&f.path)) {
                Ok(h) => {
                    s.files_hashed += 1;
                    h
                }
                Err(_) => {
                    // 文件消失/不可读：记一笔，继续（不阻断分析）。
                    s.hash_errors += 1;
                    continue;
                }
            },
        };
        analysis_store::insert_hash(
            conn,
            &f.entry_id,
            duplicate::ALGORITHM,
            &hash,
            f.size_bytes,
            f.modified_at,
            now,
        )?;
        hashed.push(duplicate::HashedEntry {
            entry_id: f.entry_id,
            path: f.path,
            size_bytes: f.size_bytes,
            modified_at: f.modified_at,
            hash,
        });
    }
    let groups = duplicate::group_duplicates(hashed);

    // ---- 2. 重复组入库（重跑幂等） ----
    analysis_store::clear_duplicate_groups_for_task(conn, task_id)?;
    for g in &groups {
        let members: Vec<(String, bool)> = g
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| (m.entry_id.clone(), i == g.keep_index))
            .collect();
        analysis_store::insert_duplicate_group(
            conn,
            duplicate::ALGORITHM,
            &g.hash,
            g.file_size,
            g.wasted_bytes(),
            &members,
            now,
        )?;
        s.duplicate_groups += 1;
        s.duplicate_copies += (g.members.len() - 1) as u64;
        s.wasted_bytes += g.wasted_bytes();
    }

    // ---- 3. 清理候选：规则命中 → 重复副本 → 大文件 ----
    analysis_store::clear_candidates_for_task(conn, task_id)?;
    let files = analysis_store::iterate_rule_targets(conn, task_id)?;
    let mut specs: Vec<CandidateSpec> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut used_rules: HashMap<&'static str, (&'static str, &'static str, &'static str)> =
        HashMap::new();

    // 3a. 规则命中（缓存/临时/安装包/开发目录）。
    for (id, path, size) in &files {
        if let Some(hit) = rules::evaluate_path(path) {
            used_rules.insert(hit.rule_id, (hit.rule_name, hit.category, hit.risk_level));
            seen.insert(id.clone());
            specs.push(CandidateSpec {
                file_entry_id: id.clone(),
                rule_id: Some(hit.rule_id.to_string()),
                category: hit.category.to_string(),
                risk_level: hit.risk_level.to_string(),
                estimated_bytes: *size,
                recommendation: hit.recommendation.to_string(),
                reason: Some(hit.reason),
            });
        }
    }
    s.rule_candidates = specs.len() as u64;

    // 3b. 重复组的非保留副本（已被规则命中的不重复出候选）。
    for g in &groups {
        let keep_name = Path::new(&g.members[g.keep_index].path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "其他副本".to_string());
        let hash_prefix: String = g.hash.chars().take(12).collect();
        for (i, m) in g.members.iter().enumerate() {
            if i == g.keep_index || !seen.insert(m.entry_id.clone()) {
                continue;
            }
            specs.push(CandidateSpec {
                file_entry_id: m.entry_id.clone(),
                rule_id: None,
                category: "duplicate_file".into(),
                risk_level: "low".into(),
                estimated_bytes: m.size_bytes,
                recommendation: "quarantine".into(),
                reason: Some(format!(
                    "{} 个相同副本之一（sha256 {hash_prefix}…），默认建议保留 {}",
                    g.members.len(),
                    keep_name
                )),
            });
            s.duplicate_candidates += 1;
        }
    }

    // 3c. 大文件（仅补上前两轮没覆盖的，避免同一文件多条候选）。
    for (id, _path, size) in &files {
        if *size >= opts.large_threshold && seen.insert(id.clone()) {
            specs.push(CandidateSpec {
                file_entry_id: id.clone(),
                rule_id: None,
                category: "large_file".into(),
                risk_level: "medium".into(),
                estimated_bytes: *size,
                recommendation: "review".into(),
                reason: Some(format!(
                    "大文件（≥ {} MiB），请人工确认用途",
                    opts.large_threshold / (1024 * 1024)
                )),
            });
            s.large_candidates += 1;
        }
    }

    // 规则行先 upsert（候选 rule_id 的外键来源），再批量写候选。
    for (rule_id, (name, category, risk)) in &used_rules {
        analysis_store::upsert_cleanup_rule(
            conn,
            rule_id,
            name,
            category,
            risk,
            r#"{"source":"builtin"}"#,
            now,
        )?;
    }
    analysis_store::insert_candidates_batch(conn, task_id, &specs, now)?;
    s.candidates_total = specs.len() as u64;
    s.candidates_bytes = specs.iter().map(|c| c.estimated_bytes).sum();

    Ok(s)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::scan_store::{insert_scan_root, insert_scan_task, FileEntryRow};
    use std::fs;
    use std::path::PathBuf;

    /// 测试树不放 /tmp：否则 unix-tmp 规则会匹配树里所有路径。
    fn test_root(tag: &str) -> PathBuf {
        std::env::current_dir()
            .unwrap()
            .join("target")
            .join("jc-an-test")
            .join(format!("{tag}-{}", std::process::id()))
    }

    /// 测试树：
    /// ```text
    /// root/
    ///   notes/a.txt            300 B ─┐ 内容相同 → 重复组
    ///   notes/old/a.txt        300 B ─┘（保留浅路径）
    ///   Library/Caches/app/db  300 B  缓存规则（与上面同大小但内容不同）
    ///   scratch.tmp            120 B  扩展名规则
    ///   gone.tmp               120 B  入库后删掉磁盘文件 → hash_errors
    ///   Downloads/setup.dmg    900 B  安装包规则
    ///   video/intro.mp4       3 MiB   大文件（阈值 1 MiB）
    /// ```
    fn sample_tree(tag: &str) -> PathBuf {
        let root = test_root(tag);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("notes/old")).unwrap();
        fs::create_dir_all(root.join("Library/Caches/app")).unwrap();
        fs::create_dir_all(root.join("Downloads")).unwrap();
        fs::create_dir_all(root.join("video")).unwrap();
        fs::write(root.join("notes/a.txt"), vec![b'A'; 300]).unwrap();
        fs::write(root.join("notes/old/a.txt"), vec![b'A'; 300]).unwrap();
        fs::write(root.join("Library/Caches/app/db"), vec![b'Z'; 300]).unwrap();
        fs::write(root.join("scratch.tmp"), vec![b's'; 120]).unwrap();
        fs::write(root.join("Downloads/setup.dmg"), vec![b'D'; 900]).unwrap();
        fs::write(root.join("video/intro.mp4"), vec![b'V'; 3 * 1024 * 1024]).unwrap();
        fs::write(root.join("gone.tmp"), vec![b'g'; 80]).unwrap();
        root
    }

    fn entry(path: &str, size: i64) -> FileEntryRow {
        let p = Path::new(path);
        FileEntryRow {
            path: path.to_string(),
            name: p.file_name().unwrap().to_string_lossy().into_owned(),
            extension: p.extension().and_then(|e| e.to_str()).map(str::to_owned),
            mime_type: None,
            file_type: "file".into(),
            size_bytes: size,
            created_at: None,
            modified_at: Some(1_700_000_000_000),
            accessed_at: None,
            device_id: Some("7".into()),
            file_id: Some({
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                path.hash(&mut h);
                h.finish().to_string()
            }),
            is_directory: false,
            is_symlink: false,
            is_hidden: false,
        }
    }

    fn setup(tag: &str) -> (rusqlite::Connection, PathBuf, String) {
        let root = sample_tree(tag);
        let mut conn = database::open_in_memory().unwrap();
        database::migrate(&conn).unwrap();
        let task = format!("task-{tag}");
        insert_scan_task(&conn, &task, "completed", Some(1), 1).unwrap();
        insert_scan_root(&conn, &task, &root.to_string_lossy(), "granted", 1).unwrap();

        let rels = [
            ("notes/a.txt", 300i64),
            ("notes/old/a.txt", 300),
            ("Library/Caches/app/db", 300),
            ("scratch.tmp", 120),
            ("Downloads/setup.dmg", 900),
            ("video/intro.mp4", 3 * 1024 * 1024),
            ("gone.tmp", 120),
        ];
        // gone.tmp 先入库再从磁盘删掉，模拟“扫描后文件消失”。
        fs::remove_file(root.join("gone.tmp")).unwrap();
        let rows: Vec<FileEntryRow> = rels
            .iter()
            .map(|(rel, size)| entry(&root.join(rel).to_string_lossy(), *size))
            .collect();
        database::scan_store::insert_files_batch(&mut conn, &task, &rows, 2).unwrap();
        (conn, root, task)
    }

    fn opts() -> AnalysisOptions {
        AnalysisOptions {
            min_dup_size: 1,
            large_threshold: 1024 * 1024,
        }
    }

    fn category_counts(conn: &Connection, task: &str) -> HashMap<String, i64> {
        let rows = analysis_store::fetch_candidates(conn, task, None, 1000).unwrap();
        let mut m: HashMap<String, i64> = HashMap::new();
        for r in rows {
            *m.entry(r.category).or_default() += 1;
        }
        m
    }

    #[test]
    fn analysis_finds_duplicates_rules_and_large_files() {
        let (mut conn, root, task) = setup("full");
        let s = run_analysis(&mut conn, &task, &opts()).unwrap();

        // gone.tmp 找不到文件 → 计一次错误，但不中断。
        assert_eq!(s.hash_errors, 1, "gone.tmp 应记哈希错误");
        // 去重候选 = 300B 组 3 个 + 120B 组 2 个；其中 gone.tmp 哈希失败。
        assert_eq!(s.files_hashed, 4, "成功的候选都要算哈希");
        assert_eq!(s.hashes_reused, 0);

        // 重复组只有一组（两个 a.txt），wasted = 300。
        assert_eq!(s.duplicate_groups, 1);
        assert_eq!(s.duplicate_copies, 1);
        assert_eq!(s.wasted_bytes, 300);

        // 候选：规则 4（caches/db + scratch.tmp + gone.tmp + setup.dmg）+ 副本 1 + 大文件 1。
        assert_eq!(s.rule_candidates, 4);
        assert_eq!(s.duplicate_candidates, 1);
        assert_eq!(s.large_candidates, 1);
        assert_eq!(s.candidates_total, 6);

        let cats = category_counts(&conn, &task);
        assert_eq!(cats["application_cache"], 1);
        assert_eq!(cats["temp_file"], 2, "scratch.tmp + gone.tmp");
        assert_eq!(cats["installer"], 1);
        assert_eq!(cats["duplicate_file"], 1);
        assert_eq!(cats["large_file"], 1, "intro.mp4 3MiB ≥ 1MiB 阈值");

        // 重复组视图：保留浅路径 notes/a.txt。
        let groups = analysis_store::fetch_duplicate_groups(&conn, &task, 10).unwrap();
        assert_eq!(groups.len(), 1);
        let keep = groups[0]
            .members
            .iter()
            .find(|m| m.keep_recommended)
            .unwrap();
        assert!(keep.path.ends_with("notes/a.txt"), "保留建议=浅路径");
        assert_eq!(groups[0].members.len(), 2);
        assert_eq!(groups[0].total_wasted_bytes, 300);

        // 规则行进了 cleanup_rules。
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM cleanup_rules", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 3, "3 条被命中的内置规则应 upsert 入库");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rerun_reuses_hashes_and_is_idempotent() {
        let (mut conn, root, task) = setup("rerun");
        let first = run_analysis(&mut conn, &task, &opts()).unwrap();
        assert_eq!(first.files_hashed, 4);

        // 重跑：可得的哈希全部复用（增量），结果计数不变。
        let second = run_analysis(&mut conn, &task, &opts()).unwrap();
        assert_eq!(second.files_hashed, 0, "重跑不重算哈希");
        assert_eq!(second.hashes_reused, 4, "gone.tmp 没有历史哈希可复用");
        // gone.tmp 复用查找命中不了（没有历史哈希），文件又不在 → 还是错误。
        assert_eq!(second.hash_errors, 1);
        assert_eq!(second.duplicate_groups, first.duplicate_groups);
        assert_eq!(second.candidates_total, first.candidates_total);
        assert_eq!(second.wasted_bytes, first.wasted_bytes);

        // 组/候选没有因重跑翻倍。
        let groups = analysis_store::fetch_duplicate_groups(&conn, &task, 10).unwrap();
        assert_eq!(groups.len(), 1);
        let cands = analysis_store::fetch_candidates(&conn, &task, None, 1000).unwrap();
        assert_eq!(cands.len(), first.candidates_total as usize);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn modified_file_invalidates_reuse() {
        let (mut conn, root, task) = setup("mutate");
        run_analysis(&mut conn, &task, &opts()).unwrap();

        // 修改其中一个 a.txt 的内容和 mtime → 下轮该文件必须重算。
        let deep = root.join("notes/old/a.txt");
        fs::write(&deep, vec![b'B'; 300]).unwrap();
        let new_mtime = 1_800_000_000_000i64;
        conn.execute(
            "UPDATE file_entries SET modified_at = ?1 WHERE path = ?2",
            rusqlite::params![new_mtime, deep.to_string_lossy().to_string()],
        )
        .unwrap();

        let s = run_analysis(&mut conn, &task, &opts()).unwrap();
        assert_eq!(s.files_hashed, 1, "mtime 变化的文件重算");
        assert_eq!(s.duplicate_groups, 0, "内容已不同，重复组消失");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unknown_task_is_not_found() {
        let mut conn = database::open_in_memory().unwrap();
        database::migrate(&conn).unwrap();
        assert!(matches!(
            run_analysis(&mut conn, "ghost", &opts()),
            Err(AnalysisError::NotFound(_))
        ));
    }

    #[test]
    fn rule_hit_wins_over_duplicate_candidate() {
        // 同一文件既是缓存目录成员又有重复：只出一条（规则优先）。
        let root = test_root("prio");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("x/.cache")).unwrap();
        fs::write(root.join("x/big.bin"), vec![b'X'; 100]).unwrap();
        fs::write(root.join("x/.cache/big.bin"), vec![b'X'; 100]).unwrap();

        let mut conn = database::open_in_memory().unwrap();
        database::migrate(&conn).unwrap();
        insert_scan_task(&conn, "tp", "completed", Some(1), 1).unwrap();
        let rows = vec![
            entry(&root.join("x/big.bin").to_string_lossy(), 100),
            entry(&root.join("x/.cache/big.bin").to_string_lossy(), 100),
        ];
        database::scan_store::insert_files_batch(&mut conn, "tp", &rows, 2).unwrap();

        let s = run_analysis(
            &mut conn,
            "tp",
            &AnalysisOptions {
                min_dup_size: 1,
                ..opts()
            },
        )
        .unwrap();
        assert_eq!(s.duplicate_groups, 1);
        assert_eq!(s.rule_candidates, 1, "缓存文件走规则候选");
        assert_eq!(s.duplicate_candidates, 0, "同文件不重复出候选");
        fs::remove_dir_all(&root).unwrap();
    }
}

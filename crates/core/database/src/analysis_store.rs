//! 分析层数据访问（Sprint 2）：哈希复用、重复组、分类统计、大文件、清理候选。
//!
//! 约定与 [`crate::scan_store`] 一致：SQL 只写在本 crate，行 id 用 UUIDv4，
//! 时间戳由调用方传入（UTC 毫秒），批量写走事务。

use rusqlite::{params, Connection};

/// 去重预筛选出的候选文件（大小在扫描内出现 ≥2 次）。
#[derive(Debug, Clone)]
pub struct DedupFileRow {
    pub entry_id: String,
    pub path: String,
    pub size_bytes: i64,
    pub modified_at: Option<i64>,
    pub device_id: Option<String>,
    pub file_id: Option<String>,
}

/// 通用文件行读取视图（大文件列表等）。
#[derive(Debug, Clone)]
pub struct FileRow {
    pub id: String,
    pub path: String,
    pub name: String,
    pub file_type: String,
    pub size_bytes: i64,
    pub modified_at: Option<i64>,
}

/// 分类统计一行（F05「按文件类型排序」的数据源）。
#[derive(Debug, Clone)]
pub struct CategoryStat {
    pub file_type: String,
    pub file_count: i64,
    pub total_bytes: i64,
}

/// 清理候选写入输入（id 由 [`insert_candidates_batch`] 生成）。
#[derive(Debug, Clone)]
pub struct CandidateSpec {
    pub file_entry_id: String,
    pub rule_id: Option<String>,
    pub category: String,
    pub risk_level: String,
    pub estimated_bytes: i64,
    pub recommendation: String,
    pub reason: Option<String>,
}

/// 清理候选读取视图（带文件路径）。
#[derive(Debug, Clone)]
pub struct CandidateView {
    pub id: String,
    pub file_entry_id: String,
    pub path: String,
    pub name: String,
    pub file_type: String,
    pub category: String,
    pub risk_level: String,
    pub estimated_bytes: i64,
    pub recommendation: String,
    pub reason: Option<String>,
}

/// 重复组成员视图。
#[derive(Debug, Clone)]
pub struct DuplicateMemberView {
    pub file_entry_id: String,
    pub path: String,
    pub name: String,
    pub keep_recommended: bool,
    pub modified_at: Option<i64>,
}

/// 重复组视图（含成员）。
#[derive(Debug, Clone)]
pub struct DuplicateGroupView {
    pub id: String,
    pub hash_value: String,
    pub file_size: i64,
    pub member_count: i64,
    pub total_wasted_bytes: i64,
    pub members: Vec<DuplicateMemberView>,
}

/// 排序方式（扫描结果排序，F05）。未知取值回落 `size_desc`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    SizeDesc,
    SizeAsc,
    ModifiedDesc,
    ModifiedAsc,
    NameAsc,
}

impl SortBy {
    pub fn parse(s: &str) -> Self {
        match s {
            "size_asc" => SortBy::SizeAsc,
            "modified_desc" => SortBy::ModifiedDesc,
            "modified_asc" => SortBy::ModifiedAsc,
            "name_asc" => SortBy::NameAsc,
            _ => SortBy::SizeDesc,
        }
    }

    /// 白名单 ORDER BY 子句（不做字符串拼接注入）。
    fn order_sql(self) -> &'static str {
        match self {
            SortBy::SizeDesc => "size_bytes DESC, id ASC",
            SortBy::SizeAsc => "size_bytes ASC, id ASC",
            SortBy::ModifiedDesc => "COALESCE(modified_at, 0) DESC, id ASC",
            SortBy::ModifiedAsc => "COALESCE(modified_at, 9223372036854775807) ASC, id ASC",
            SortBy::NameAsc => "name COLLATE NOCASE ASC, id ASC",
        }
    }
}

// ============ 哈希（含跨任务复用 = 增量） ============

/// 该任务内「大小出现 ≥2 次」的普通文件（§3.5 大小预筛选：
/// 单个文件没有重复候选就不算哈希）。
pub fn dedup_candidate_files(
    conn: &Connection,
    scan_task_id: &str,
    min_size: i64,
) -> rusqlite::Result<Vec<DedupFileRow>> {
    let mut stmt = conn.prepare(
        "SELECT fe.id, fe.path, fe.size_bytes, fe.modified_at, fe.device_id, fe.file_id
         FROM file_entries fe
         WHERE fe.scan_task_id = ?1
           AND fe.is_directory = 0 AND fe.is_symlink = 0
           AND fe.size_bytes >= ?2
           AND fe.size_bytes IN (
               SELECT size_bytes FROM file_entries
               WHERE scan_task_id = ?1 AND is_directory = 0 AND is_symlink = 0
               GROUP BY size_bytes HAVING COUNT(*) >= 2)
         ORDER BY fe.size_bytes DESC, fe.path ASC",
    )?;
    let rows = stmt.query_map(params![scan_task_id, min_size], |r| {
        Ok(DedupFileRow {
            entry_id: r.get(0)?,
            path: r.get(1)?,
            size_bytes: r.get(2)?,
            modified_at: r.get(3)?,
            device_id: r.get(4)?,
            file_id: r.get(5)?,
        })
    })?;
    rows.collect()
}

/// 跨扫描复用哈希：同一文件身份（优先 device/file id，退化到路径）
/// 且 size+mtime 都没变的历史哈希（§3.5「已计算过且文件未发生变化的哈希可复用」）。
pub fn reusable_hash(
    conn: &Connection,
    algorithm: &str,
    size_bytes: i64,
    modified_at: Option<i64>,
    device_id: Option<&str>,
    file_id: Option<&str>,
    path: &str,
) -> rusqlite::Result<Option<String>> {
    let mut stmt = conn.prepare(
        "SELECT fh.hash_value
         FROM file_hashes fh
         JOIN file_entries fe ON fh.file_entry_id = fe.id
         WHERE fh.algorithm = ?1
           AND fh.file_size = ?2
           AND ((fh.modified_at IS NULL AND ?3 IS NULL) OR fh.modified_at = ?3)
           AND (
                 (?4 IS NOT NULL AND ?5 IS NOT NULL
                      AND fe.device_id = ?4 AND fe.file_id = ?5)
                 OR fe.path = ?6
               )
         LIMIT 1",
    )?;
    let mut rows = stmt.query_map(
        params![algorithm, size_bytes, modified_at, device_id, file_id, path],
        |r| r.get::<_, String>(0),
    )?;
    rows.next().transpose()
}

/// 写入（或替换）一条哈希。
pub fn insert_hash(
    conn: &Connection,
    file_entry_id: &str,
    algorithm: &str,
    hash_value: &str,
    file_size: i64,
    modified_at: Option<i64>,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO file_hashes
             (id, file_entry_id, algorithm, hash_value, file_size, modified_at, computed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            uuid::Uuid::new_v4().to_string(),
            file_entry_id,
            algorithm,
            hash_value,
            file_size,
            modified_at,
            now
        ],
    )?;
    Ok(())
}

/// 重跑分析前清掉本任务旧哈希（不影响其他任务的复用来源）。
pub fn clear_hashes_for_task(conn: &Connection, scan_task_id: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM file_hashes
         WHERE file_entry_id IN (SELECT id FROM file_entries WHERE scan_task_id = ?1)",
        params![scan_task_id],
    )
}

// ============ 重复组 ============

/// 清空该任务关联的重复组（重跑幂等），并顺带清掉失去组的孤儿成员行。
pub fn clear_duplicate_groups_for_task(
    conn: &mut Connection,
    scan_task_id: &str,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    // 先删成员再删组：FK 是即时约束，反序会撞组的外键。
    tx.execute(
        "DELETE FROM duplicate_members WHERE group_id IN (
             SELECT dm.group_id FROM duplicate_members dm
             JOIN file_entries fe ON dm.file_entry_id = fe.id
             WHERE fe.scan_task_id = ?1)",
        params![scan_task_id],
    )?;
    tx.execute(
        "DELETE FROM duplicate_groups
         WHERE id NOT IN (SELECT group_id FROM duplicate_members)",
        [],
    )?;
    tx.commit()
}

/// 写入一个重复组及其成员；`members` 为 (file_entry_id, keep_recommended)。
pub fn insert_duplicate_group(
    conn: &mut Connection,
    algorithm: &str,
    hash_value: &str,
    file_size: i64,
    wasted_bytes: i64,
    members: &[(String, bool)],
    now: i64,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let group_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO duplicate_groups
             (id, algorithm, hash_value, file_size, member_count, total_wasted_bytes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            group_id,
            algorithm,
            hash_value,
            file_size,
            members.len() as i64,
            wasted_bytes,
            now
        ],
    )?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO duplicate_members (id, group_id, file_entry_id, keep_recommended)
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (entry_id, keep) in members {
            stmt.execute(params![
                uuid::Uuid::new_v4().to_string(),
                group_id,
                entry_id,
                *keep
            ])?;
        }
    }
    tx.commit()
}

/// 该任务的重复组（按浪费空间降序），含成员明细。
pub fn fetch_duplicate_groups(
    conn: &Connection,
    scan_task_id: &str,
    limit: i64,
) -> rusqlite::Result<Vec<DuplicateGroupView>> {
    let mut stmt = conn.prepare(
        "SELECT dg.id, dg.hash_value, dg.file_size, dg.member_count, dg.total_wasted_bytes
         FROM duplicate_groups dg
         WHERE EXISTS (
             SELECT 1 FROM duplicate_members dm
             JOIN file_entries fe ON dm.file_entry_id = fe.id
             WHERE dm.group_id = dg.id AND fe.scan_task_id = ?1)
         ORDER BY dg.total_wasted_bytes DESC, dg.id ASC
         LIMIT ?2",
    )?;
    let groups: Vec<DuplicateGroupView> = stmt
        .query_map(params![scan_task_id, limit], |r| {
            Ok(DuplicateGroupView {
                id: r.get(0)?,
                hash_value: r.get(1)?,
                file_size: r.get(2)?,
                member_count: r.get(3)?,
                total_wasted_bytes: r.get(4)?,
                members: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    drop(stmt);

    let mut member_stmt = conn.prepare(
        "SELECT dm.file_entry_id, fe.path, fe.name, dm.keep_recommended, fe.modified_at
         FROM duplicate_members dm
         JOIN file_entries fe ON dm.file_entry_id = fe.id
         WHERE dm.group_id = ?1
         ORDER BY fe.path ASC",
    )?;
    let mut out = Vec::with_capacity(groups.len());
    for mut g in groups {
        let members = member_stmt
            .query_map(params![g.id], |r| {
                Ok(DuplicateMemberView {
                    file_entry_id: r.get(0)?,
                    path: r.get(1)?,
                    name: r.get(2)?,
                    keep_recommended: r.get(3)?,
                    modified_at: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        g.members = members;
        out.push(g);
    }
    Ok(out)
}

// ============ 查询：大文件 / 分类统计 / 文件遍历 ============

/// 排序取文件（F05：Top 100、按类型/目录/时间排序）。
pub fn query_files(
    conn: &Connection,
    scan_task_id: &str,
    min_size: i64,
    file_type: Option<&str>,
    sort: SortBy,
    limit: i64,
) -> rusqlite::Result<Vec<FileRow>> {
    let sql = format!(
        "SELECT id, path, name, file_type, size_bytes, modified_at
         FROM file_entries
         WHERE scan_task_id = ?1 AND is_directory = 0 AND is_symlink = 0
           AND size_bytes >= ?2
           AND (?4 IS NULL OR file_type = ?4)
         ORDER BY {}
         LIMIT ?3",
        sort.order_sql()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![scan_task_id, min_size, limit, file_type], |r| {
        Ok(FileRow {
            id: r.get(0)?,
            path: r.get(1)?,
            name: r.get(2)?,
            file_type: r.get(3)?,
            size_bytes: r.get(4)?,
            modified_at: r.get(5)?,
        })
    })?;
    rows.collect()
}

/// 按 file_type 聚合（Sprint 2「文件分类统计」；目录与符号链接不计）。
pub fn query_category_stats(
    conn: &Connection,
    scan_task_id: &str,
) -> rusqlite::Result<Vec<CategoryStat>> {
    let mut stmt = conn.prepare(
        "SELECT file_type, COUNT(*) AS n, SUM(size_bytes) AS t
         FROM file_entries
         WHERE scan_task_id = ?1 AND is_directory = 0 AND is_symlink = 0
         GROUP BY file_type
         ORDER BY t DESC, n DESC",
    )?;
    let rows = stmt.query_map(params![scan_task_id], |r| {
        Ok(CategoryStat {
            file_type: r.get(0)?,
            file_count: r.get(1)?,
            total_bytes: r.get(2)?,
        })
    })?;
    rows.collect()
}

/// 任务内全部普通文件（规则匹配的输入流；只取必要列）。
pub fn iterate_rule_targets(
    conn: &Connection,
    scan_task_id: &str,
) -> rusqlite::Result<Vec<(String, String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, size_bytes
         FROM file_entries
         WHERE scan_task_id = ?1 AND is_directory = 0 AND is_symlink = 0
         ORDER BY path ASC",
    )?;
    let rows = stmt.query_map(params![scan_task_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    rows.collect()
}

// ============ 清理候选 ============

/// 内置规则行 upsert（候选的 rule_id 外键来源）。
pub fn upsert_cleanup_rule(
    conn: &Connection,
    id: &str,
    rule_name: &str,
    category: &str,
    risk_level: &str,
    rule_config_json: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO cleanup_rules
             (id, rule_name, category, platform, rule_version, risk_level, enabled, rule_config_json, updated_at)
         VALUES (?1, ?2, ?3, 'all', 1, ?4, 1, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
             rule_name = excluded.rule_name,
             category = excluded.category,
             risk_level = excluded.risk_level,
             rule_config_json = excluded.rule_config_json,
             updated_at = excluded.updated_at",
        params![id, rule_name, category, risk_level, rule_config_json, now],
    )?;
    Ok(())
}

/// 重跑候选生成前清空该任务旧候选。
pub fn clear_candidates_for_task(conn: &Connection, scan_task_id: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM cleanup_candidates WHERE scan_task_id = ?1",
        params![scan_task_id],
    )
}

/// 批量写入候选（一个事务）。
pub fn insert_candidates_batch(
    conn: &mut Connection,
    scan_task_id: &str,
    rows: &[CandidateSpec],
    now: i64,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO cleanup_candidates
                 (id, scan_task_id, file_entry_id, rule_id, category, risk_level,
                  estimated_bytes, recommendation, reason, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10)",
        )?;
        for r in rows {
            stmt.execute(params![
                uuid::Uuid::new_v4().to_string(),
                scan_task_id,
                r.file_entry_id,
                r.rule_id,
                r.category,
                r.risk_level,
                r.estimated_bytes,
                r.recommendation,
                r.reason,
                now
            ])?;
        }
    }
    tx.commit()
}

/// 读取候选（可按类别过滤，按预计释放空间降序）。
pub fn fetch_candidates(
    conn: &Connection,
    scan_task_id: &str,
    category: Option<&str>,
    limit: i64,
) -> rusqlite::Result<Vec<CandidateView>> {
    let mut stmt = conn.prepare(
        "SELECT cc.id, cc.file_entry_id, fe.path, fe.name, fe.file_type,
                cc.category, cc.risk_level, cc.estimated_bytes, cc.recommendation, cc.reason
         FROM cleanup_candidates cc
         JOIN file_entries fe ON cc.file_entry_id = fe.id
         WHERE cc.scan_task_id = ?1 AND (?3 IS NULL OR cc.category = ?3)
         ORDER BY cc.estimated_bytes DESC, cc.id ASC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![scan_task_id, limit, category], |r| {
        Ok(CandidateView {
            id: r.get(0)?,
            file_entry_id: r.get(1)?,
            path: r.get(2)?,
            name: r.get(3)?,
            file_type: r.get(4)?,
            category: r.get(5)?,
            risk_level: r.get(6)?,
            estimated_bytes: r.get(7)?,
            recommendation: r.get(8)?,
            reason: r.get(9)?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan_store::{insert_scan_task, FileEntryRow};
    use crate::{migrate, open_in_memory};

    fn add_task(conn: &Connection, id: &str) {
        insert_scan_task(conn, id, "completed", Some(1), 1).unwrap();
    }

    fn entry(name: &str, path: &str, file_type: &str, size: i64) -> FileEntryRow {
        FileEntryRow {
            path: path.to_string(),
            name: name.to_string(),
            extension: None,
            mime_type: None,
            file_type: file_type.to_string(),
            size_bytes: size,
            created_at: None,
            modified_at: Some(1_700_000_000_000),
            accessed_at: None,
            device_id: Some("42".into()),
            file_id: Some(name.len().to_string()),
            is_directory: false,
            is_symlink: false,
            is_hidden: false,
        }
    }

    /// 返回写入后的 file_entries.id（按 path 查回）。
    fn entry_id(conn: &Connection, path: &str) -> String {
        conn.query_row(
            "SELECT id FROM file_entries WHERE path = ?1",
            params![path],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn dedup_prefilter_only_multi_size_files() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "t1");
        insert_files_batch_all(
            &mut conn,
            "t1",
            vec![
                entry("a1", "/x/a1", "file", 100),
                entry("a2", "/x/a2", "file", 100),
                entry("solo", "/x/solo", "file", 77), // 唯一大小 → 不哈希
                entry("d1", "/x/d1", "file", 10),
                entry("d2", "/x/d2", "file", 10),
            ],
        );
        // 目录大小 100 不计入候选。
        insert_files_batch_all(
            &mut conn,
            "t1",
            vec![{
                let mut d = entry("bigdir", "/x/bigdir", "directory", 100);
                d.is_directory = true;
                d
            }],
        );

        let cands = dedup_candidate_files(&conn, "t1", 1).unwrap();
        let paths: Vec<&str> = cands.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths.len(), 4);
        assert!(!paths.contains(&"/x/solo"));
        assert!(!paths.contains(&"/x/bigdir"));

        // min_size 抬高后只剩 100 大小组。
        let cands = dedup_candidate_files(&conn, "t1", 50).unwrap();
        assert_eq!(cands.len(), 2);
    }

    #[test]
    fn hash_reuse_by_identity_and_expiry_on_mtime() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "tA");
        add_task(&conn, "tB");
        insert_files_batch_all(
            &mut conn,
            "tA",
            vec![entry("orig", "/data/orig.bin", "file", 500)],
        );
        insert_hash(
            &conn,
            &entry_id(&conn, "/data/orig.bin"),
            "sha256",
            "h1",
            500,
            Some(1_700_000_000_000),
            10,
        )
        .unwrap();

        // 同一 dev/ino + size + mtime → 复用（即使路径不同，如移动后的文件）。
        let h = reusable_hash(
            &conn,
            "sha256",
            500,
            Some(1_700_000_000_000),
            Some("42"),
            Some(&"4".to_string()),
            "/moved/name.bin",
        )
        .unwrap();
        assert_eq!(h.as_deref(), Some("h1"));

        // 同路径但 mtime 变了 → 不复用（文件被修改，旧哈希作废）。
        let h = reusable_hash(
            &conn,
            "sha256",
            500,
            Some(1_800_000_000_000),
            None,
            None,
            "/data/orig.bin",
        )
        .unwrap();
        assert_eq!(h, None);

        // 同路径、size/mtime 一致 → 复用。
        let h = reusable_hash(
            &conn,
            "sha256",
            500,
            Some(1_700_000_000_000),
            None,
            None,
            "/data/orig.bin",
        )
        .unwrap();
        assert_eq!(h.as_deref(), Some("h1"));

        // 大小不同 → 不复用。
        let h = reusable_hash(
            &conn,
            "sha256",
            501,
            Some(1_700_000_000_000),
            Some("42"),
            Some(&"4".to_string()),
            "/x/y",
        )
        .unwrap();
        assert_eq!(h, None);

        // 清掉本任务哈希后不再有复用来源；其他任务的不受影响。
        clear_hashes_for_task(&conn, "tA").unwrap();
        let h = reusable_hash(
            &conn,
            "sha256",
            500,
            Some(1_700_000_000_000),
            None,
            None,
            "/data/orig.bin",
        )
        .unwrap();
        assert_eq!(h, None);
        insert_files_batch_all(
            &mut conn,
            "tB",
            vec![entry("keep", "/data/keep.bin", "file", 9)],
        );
        insert_hash(
            &conn,
            &entry_id(&conn, "/data/keep.bin"),
            "sha256",
            "h9",
            9,
            Some(1),
            11,
        )
        .unwrap();
        clear_hashes_for_task(&conn, "tB").unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM file_hashes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "两个任务的哈希都被清（tA 已先清）");
    }

    #[test]
    fn duplicate_group_roundtrip_with_keep_flag() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "t1");
        insert_files_batch_all(
            &mut conn,
            "t1",
            vec![
                entry("copy1", "/a/copy1", "file", 1000),
                entry("copy2", "/b/copy2", "file", 1000),
                entry("copy3", "/c/copy3", "file", 1000),
            ],
        );
        let ids: Vec<String> = ["/a/copy1", "/b/copy2", "/c/copy3"]
            .iter()
            .map(|p| entry_id(&conn, p))
            .collect();

        insert_duplicate_group(
            &mut conn,
            "sha256",
            "abc",
            1000,
            2000,
            &[
                (ids[0].clone(), true),
                (ids[1].clone(), false),
                (ids[2].clone(), false),
            ],
            99,
        )
        .unwrap();

        let groups = fetch_duplicate_groups(&conn, "t1", 10).unwrap();
        assert_eq!(groups.len(), 1);
        let g = &groups[0];
        assert_eq!(g.member_count, 3);
        assert_eq!(g.total_wasted_bytes, 2000);
        assert_eq!(g.members.len(), 3);
        assert_eq!(g.members[0].path, "/a/copy1", "成员按路径排序");
        assert!(g.members[0].keep_recommended);
        assert!(!g.members[1].keep_recommended);

        // 重跑清空后再写，不残留旧组。
        clear_duplicate_groups_for_task(&mut conn, "t1").unwrap();
        assert!(fetch_duplicate_groups(&conn, "t1", 10).unwrap().is_empty());
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM duplicate_members", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "成员行随组一起清掉");
    }

    #[test]
    fn query_files_sorting_and_filters() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "t1");
        insert_files_batch_all(
            &mut conn,
            "t1",
            vec![
                entry("big.bin", "/x/big.bin", "file", 1000),
                entry("mid.mp4", "/x/mid.mp4", "video", 500),
                entry("small.txt", "/x/small.txt", "document", 10),
            ],
        );

        let top = query_files(&conn, "t1", 0, None, SortBy::SizeDesc, 2).unwrap();
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "big.bin");

        let asc = query_files(&conn, "t1", 0, None, SortBy::SizeAsc, 10).unwrap();
        assert_eq!(asc[0].name, "small.txt");

        let videos = query_files(&conn, "t1", 0, Some("video"), SortBy::SizeDesc, 10).unwrap();
        assert_eq!(videos.len(), 1);

        // min_size 过滤。
        let only_big = query_files(&conn, "t1", 600, None, SortBy::parse("whatever"), 10).unwrap();
        assert_eq!(only_big.len(), 1);

        let by_name = query_files(&conn, "t1", 0, None, SortBy::NameAsc, 10).unwrap();
        let names: Vec<&str> = by_name.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["big.bin", "mid.mp4", "small.txt"]);

        // 未识别排序字符串回落 size_desc。
        assert_eq!(SortBy::parse("nonsense"), SortBy::SizeDesc);
    }

    #[test]
    fn category_stats_sums_by_type() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "t1");
        insert_files_batch_all(
            &mut conn,
            "t1",
            vec![
                entry("v1", "/x/v1", "video", 700),
                entry("v2", "/x/v2", "video", 300),
                entry("d1", "/x/d1", "document", 50),
            ],
        );
        let mut dir = entry("dir", "/x/dir", "directory", 0);
        dir.is_directory = true;
        insert_files_batch_all(&mut conn, "t1", vec![dir]);

        let stats = query_category_stats(&conn, "t1").unwrap();
        assert_eq!(stats.len(), 2, "目录不参与统计");
        assert_eq!(stats[0].file_type, "video");
        assert_eq!(stats[0].file_count, 2);
        assert_eq!(stats[0].total_bytes, 1000);
        assert_eq!(stats[1].file_type, "document");
    }

    #[test]
    fn candidates_lifecycle() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "t1");
        insert_files_batch_all(
            &mut conn,
            "t1",
            vec![entry("x.tmp", "/tmp/x.tmp", "file", 42)],
        );
        let eid = entry_id(&conn, "/tmp/x.tmp");

        upsert_cleanup_rule(
            &conn,
            "temp-extension",
            "临时/备份扩展名",
            "temp_file",
            "low",
            "{}",
            5,
        )
        .unwrap();
        upsert_cleanup_rule(
            &conn,
            "temp-extension",
            "改名了",
            "temp_file",
            "low",
            "{}",
            6,
        )
        .unwrap(); // 幂等 upsert

        let spec = CandidateSpec {
            file_entry_id: eid.clone(),
            rule_id: Some("temp-extension".into()),
            category: "temp_file".into(),
            risk_level: "low".into(),
            estimated_bytes: 42,
            recommendation: "review_and_clean".into(),
            reason: Some("命中内置规则".into()),
        };
        insert_candidates_batch(&mut conn, "t1", &[spec.clone()], 7).unwrap();
        insert_candidates_batch(&mut conn, "t1", &[spec], 8).unwrap(); // 不同候选 id，允许两行

        let all = fetch_candidates(&conn, "t1", None, 100).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].path, "/tmp/x.tmp");
        assert_eq!(all[0].risk_level, "low");
        assert_eq!(all[0].estimated_bytes, 42);

        let dup_only = fetch_candidates(&conn, "t1", Some("duplicate_file"), 100).unwrap();
        assert!(dup_only.is_empty(), "类别过滤生效");

        assert_eq!(clear_candidates_for_task(&conn, "t1").unwrap(), 2);
        assert!(fetch_candidates(&conn, "t1", None, 100).unwrap().is_empty());

        let rule_name: String = conn
            .query_row(
                "SELECT rule_name FROM cleanup_rules WHERE id = 'temp-extension'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rule_name, "改名了", "upsert 更新了名称");
    }

    #[test]
    fn candidate_without_file_entry_is_rejected() {
        let mut conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        add_task(&conn, "t1");
        let spec = CandidateSpec {
            file_entry_id: "ghost".into(),
            rule_id: None,
            category: "large_file".into(),
            risk_level: "medium".into(),
            estimated_bytes: 1,
            recommendation: "review".into(),
            reason: None,
        };
        // file_entry_id 外键约束。
        assert!(insert_candidates_batch(&mut conn, "t1", &[spec], 1).is_err());
    }

    fn insert_files_batch_all(conn: &mut Connection, task: &str, rows: Vec<FileEntryRow>) {
        crate::scan_store::insert_files_batch(conn, task, &rows, 1).unwrap();
    }
}

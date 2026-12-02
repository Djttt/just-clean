//! The flutter_rust_bridge surface. Every type here must stay FFI-friendly
//! (plain data, `Result<_, String>`); domain types are mapped, not leaked.

use flutter_rust_bridge::frb;

/// Disk overview row (maps `storage::DiskInfo`).
#[frb]
#[derive(Debug, Clone)]
pub struct ApiDiskInfo {
    pub mount_point: String,
    pub volume_name: Option<String>,
    pub filesystem: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub platform: String,
}

impl From<storage::DiskInfo> for ApiDiskInfo {
    fn from(d: storage::DiskInfo) -> Self {
        Self {
            mount_point: d.mount_point,
            volume_name: d.volume_name,
            filesystem: d.filesystem,
            total_bytes: d.total_bytes,
            available_bytes: d.available_bytes,
            used_bytes: d.used_bytes,
            platform: d.platform,
        }
    }
}

/// List mounted disks — the F01 data source shown on the Flutter dashboard.
pub fn get_disk_infos() -> Vec<ApiDiskInfo> {
    storage::get_disk_infos()
        .into_iter()
        .map(ApiDiskInfo::from)
        .collect()
}

/// Result of opening + migrating the SQLite database.
#[frb]
#[derive(Debug, Clone)]
pub struct ApiDbStatus {
    pub path: String,
    pub schema_version: i64,
    pub tables: i64,
    pub applied_migrations: Vec<i64>,
}

/// Open (creating if needed) the database at `path` and apply migrations.
/// Idempotent: re-running on a migrated database applies nothing.
pub fn init_database(path: String) -> Result<ApiDbStatus, String> {
    let conn = database::open(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    let applied = database::migrate(&conn).map_err(|e| e.to_string())?;
    let version = database::schema_version(&conn).map_err(|e| e.to_string())?;
    let tables = database::table_count(&conn).map_err(|e| e.to_string())?;
    Ok(ApiDbStatus {
        path,
        schema_version: version,
        tables: tables as i64,
        applied_migrations: applied,
    })
}

// ============ 扫描任务（Sprint 1） ============

use std::path::PathBuf;
use std::sync::LazyLock;

/// 进程级扫描任务注册表（FFI 场景一个全局实例即可）。
static SCAN_TASKS: LazyLock<task_manager::TaskManager> =
    LazyLock::new(task_manager::TaskManager::new);

/// 扫描任务状态快照（UI 轮询用，建议 100–300ms 间隔）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiScanSnapshot {
    pub task_id: String,
    pub roots: Vec<String>,
    pub status: String,
    pub files_scanned: u64,
    pub dirs_scanned: u64,
    pub bytes_scanned: u64,
    pub errors_count: u64,
    pub current_path: Option<String>,
}

impl From<task_manager::ScanSnapshot> for ApiScanSnapshot {
    fn from(s: task_manager::ScanSnapshot) -> Self {
        Self {
            task_id: s.task_id,
            roots: s.roots,
            status: s.status,
            files_scanned: s.files_scanned,
            dirs_scanned: s.dirs_scanned,
            bytes_scanned: s.bytes_scanned,
            errors_count: s.errors_count,
            current_path: s.current_path,
        }
    }
}

/// 启动一次后台扫描（`roots` = 用户授权目录），立即返回 task id。
pub fn start_scan(
    db_path: String,
    roots: Vec<String>,
    max_depth: Option<u64>,
) -> Result<String, String> {
    let cfg = task_manager::StartConfig {
        roots: roots.into_iter().map(PathBuf::from).collect(),
        max_depth: max_depth.map(|d| d as usize),
        include_hidden: true,
    };
    SCAN_TASKS
        .start(std::path::Path::new(&db_path), cfg)
        .map_err(|e| e.to_string())
}

/// 轮询任务快照；任务不存在返回 `None`。
pub fn get_scan_snapshot(task_id: String) -> Option<ApiScanSnapshot> {
    SCAN_TASKS.snapshot(&task_id).map(ApiScanSnapshot::from)
}

/// 暂停（扫描循环会在当前条目处阻塞）。
pub fn pause_scan(task_id: String) -> Result<(), String> {
    SCAN_TASKS.pause(&task_id).map_err(|e| e.to_string())
}

/// 继续。
pub fn resume_scan(task_id: String) -> Result<(), String> {
    SCAN_TASKS.resume(&task_id).map_err(|e| e.to_string())
}

/// 取消；最终状态由扫描线程落为 `cancelled`。
pub fn cancel_scan(task_id: String) -> Result<(), String> {
    SCAN_TASKS.cancel(&task_id).map_err(|e| e.to_string())
}

// ============ 文件分析（Sprint 2） ============

/// 打开分析查询用的连接（每次调用都 migrate，幂等且便宜）。
fn open_conn(db_path: &str) -> Result<rusqlite::Connection, String> {
    let conn = database::open(std::path::Path::new(db_path)).map_err(|e| e.to_string())?;
    database::migrate(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}

/// 文件行（大文件列表等）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiFileRow {
    pub id: String,
    pub path: String,
    pub name: String,
    pub file_type: String,
    pub size_bytes: i64,
    pub modified_at: Option<i64>,
}

impl From<database::analysis_store::FileRow> for ApiFileRow {
    fn from(r: database::analysis_store::FileRow) -> Self {
        Self {
            id: r.id,
            path: r.path,
            name: r.name,
            file_type: r.file_type,
            size_bytes: r.size_bytes,
            modified_at: r.modified_at,
        }
    }
}

/// 分类统计一行。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCategoryStat {
    pub file_type: String,
    pub file_count: i64,
    pub total_bytes: i64,
}

/// 一次分析的汇总。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiAnalysisSummary {
    pub files_hashed: i64,
    pub hashes_reused: i64,
    pub hash_errors: i64,
    pub duplicate_groups: i64,
    pub duplicate_copies: i64,
    pub wasted_bytes: i64,
    pub rule_candidates: i64,
    pub duplicate_candidates: i64,
    pub large_candidates: i64,
    pub candidates_total: i64,
    pub candidates_bytes: i64,
}

/// 重复组成员。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiDuplicateMember {
    pub file_entry_id: String,
    pub path: String,
    pub name: String,
    pub keep_recommended: bool,
    pub modified_at: Option<i64>,
}

/// 重复组（含成员；hash 只带前 12 位，UI 展示够用）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiDuplicateGroup {
    pub id: String,
    pub hash_prefix: String,
    pub file_size: i64,
    pub member_count: i64,
    pub total_wasted_bytes: i64,
    pub members: Vec<ApiDuplicateMember>,
}

/// 清理候选（结构化：类别 + 风险 + 建议 + 理由，§F03 输出原则）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCleanupCandidate {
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

/// 对已完成的扫描跑分析：哈希去重 + 重复组 + 清理候选。
/// CPU/IO 密集，走后台线程池，UI 侧 await 即可。
pub async fn run_analysis(
    db_path: String,
    task_id: String,
    min_dup_size: Option<i64>,
    large_threshold: Option<i64>,
) -> Result<ApiAnalysisSummary, String> {
    let opts = analyzer::AnalysisOptions {
        min_dup_size: min_dup_size.unwrap_or(analyzer::DEFAULT_MIN_DUP_SIZE),
        large_threshold: large_threshold.unwrap_or(analyzer::DEFAULT_LARGE_THRESHOLD),
    };
    let mut conn = open_conn(&db_path)?;
    let s = analyzer::run_analysis(&mut conn, &task_id, &opts).map_err(|e| e.to_string())?;
    Ok(ApiAnalysisSummary {
        files_hashed: s.files_hashed as i64,
        hashes_reused: s.hashes_reused as i64,
        hash_errors: s.hash_errors as i64,
        duplicate_groups: s.duplicate_groups as i64,
        duplicate_copies: s.duplicate_copies as i64,
        wasted_bytes: s.wasted_bytes,
        rule_candidates: s.rule_candidates as i64,
        duplicate_candidates: s.duplicate_candidates as i64,
        large_candidates: s.large_candidates as i64,
        candidates_total: s.candidates_total as i64,
        candidates_bytes: s.candidates_bytes,
    })
}

/// 排序取文件（F05）。`sort_by`: size_desc | size_asc | modified_desc |
/// modified_asc | name_asc；`min_size_bytes` 默认 0，`limit` 默认 100。
pub async fn get_large_files(
    db_path: String,
    task_id: String,
    min_size_bytes: Option<i64>,
    limit: Option<i64>,
    sort_by: Option<String>,
) -> Result<Vec<ApiFileRow>, String> {
    let conn = open_conn(&db_path)?;
    let sort = database::analysis_store::SortBy::parse(&sort_by.unwrap_or_default());
    let rows = database::analysis_store::query_files(
        &conn,
        &task_id,
        min_size_bytes.unwrap_or(0),
        None,
        sort,
        limit.unwrap_or(100),
    )
    .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(ApiFileRow::from).collect())
}

/// 按类型分类统计（F05「空间占用分类」）。
pub async fn get_category_stats(
    db_path: String,
    task_id: String,
) -> Result<Vec<ApiCategoryStat>, String> {
    let conn = open_conn(&db_path)?;
    let stats = database::analysis_store::query_category_stats(&conn, &task_id)
        .map_err(|e| e.to_string())?;
    Ok(stats
        .into_iter()
        .map(|s| ApiCategoryStat {
            file_type: s.file_type,
            file_count: s.file_count,
            total_bytes: s.total_bytes,
        })
        .collect())
}

/// 重复组列表（按浪费空间降序）。
pub async fn get_duplicate_groups(
    db_path: String,
    task_id: String,
    limit: Option<i64>,
) -> Result<Vec<ApiDuplicateGroup>, String> {
    let conn = open_conn(&db_path)?;
    let groups =
        database::analysis_store::fetch_duplicate_groups(&conn, &task_id, limit.unwrap_or(50))
            .map_err(|e| e.to_string())?;
    Ok(groups
        .into_iter()
        .map(|g| ApiDuplicateGroup {
            id: g.id,
            hash_prefix: g.hash_value.chars().take(12).collect(),
            file_size: g.file_size,
            member_count: g.member_count,
            total_wasted_bytes: g.total_wasted_bytes,
            members: g
                .members
                .into_iter()
                .map(|m| ApiDuplicateMember {
                    file_entry_id: m.file_entry_id,
                    path: m.path,
                    name: m.name,
                    keep_recommended: m.keep_recommended,
                    modified_at: m.modified_at,
                })
                .collect(),
        })
        .collect())
}

/// 清理候选列表（可按 category 过滤）。
pub async fn get_cleanup_candidates(
    db_path: String,
    task_id: String,
    category: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<ApiCleanupCandidate>, String> {
    let conn = open_conn(&db_path)?;
    let rows = database::analysis_store::fetch_candidates(
        &conn,
        &task_id,
        category.as_deref(),
        limit.unwrap_or(200),
    )
    .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|r| ApiCleanupCandidate {
            id: r.id,
            file_entry_id: r.file_entry_id,
            path: r.path,
            name: r.name,
            file_type: r.file_type,
            category: r.category,
            risk_level: r.risk_level,
            estimated_bytes: r.estimated_bytes,
            recommendation: r.recommendation,
            reason: r.reason,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_infos_available_via_ffi_surface() {
        let disks = get_disk_infos();
        assert!(!disks.is_empty());
        assert!(disks.iter().all(|d| d.used_bytes <= d.total_bytes));
    }

    #[test]
    fn init_database_end_to_end() {
        let dir = std::env::temp_dir().join(format!("jc-ffi-{}", line!()));
        let path = dir.join("spacepilot.db").to_string_lossy().into_owned();

        let first = init_database(path.clone()).unwrap();
        assert_eq!(first.schema_version, database::SCHEMA_VERSION);
        assert_eq!(first.applied_migrations, vec![1, 2]);
        assert_eq!(first.tables, 15);

        let second = init_database(path.clone()).unwrap();
        assert!(second.applied_migrations.is_empty());
        assert_eq!(second.tables, 15);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sprint 1 验收链路：start_scan → 轮询快照 → 结果入库。
    #[test]
    fn scan_api_completes_and_persists() {
        use std::time::{Duration, Instant};

        let dir = std::env::temp_dir().join(format!("jc-ffi-scan-{}", line!()));
        let _ = std::fs::remove_dir_all(&dir);
        // 扫描树与数据库分开放，避免 scan.db/-wal 被当作普通文件计入统计。
        let tree = dir.join("tree");
        std::fs::create_dir_all(tree.join("sub")).unwrap();
        std::fs::write(tree.join("a.txt"), vec![b'x'; 100]).unwrap();
        std::fs::write(tree.join("sub/b.jpg"), vec![b'x'; 50]).unwrap();
        std::fs::write(tree.join("sub/deep.bin"), vec![b'x'; 25]).unwrap();
        let db = dir.join("scan.db").to_string_lossy().into_owned();

        let id = start_scan(db.clone(), vec![tree.to_string_lossy().into_owned()], None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let snap = loop {
            let s = get_scan_snapshot(id.clone()).expect("task registered");
            if task_manager::status::is_terminal(&s.status) {
                break s;
            }
            assert!(Instant::now() < deadline, "scan stuck: {s:?}");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(snap.status, "completed");
        assert_eq!(snap.files_scanned, 3);
        assert_eq!(snap.bytes_scanned, 175);
        assert_eq!(snap.dirs_scanned, 2);

        // 入库核对：文件行 + 类型识别。
        let conn = database::open(std::path::Path::new(&db)).unwrap();
        assert_eq!(
            database::scan_store::count_file_entries(&conn, &id).unwrap(),
            5
        );
        let images: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_entries WHERE scan_task_id=?1 AND file_type='image'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(images, 1);

        // 未知任务的轮询/控制接口。
        assert!(get_scan_snapshot("missing".into()).is_none());
        assert!(cancel_scan("missing".into()).is_err());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sprint 2 验收链路：扫描 → 分析 → 大文件 / 分类统计 / 重复组 / 清理候选。
    #[tokio::test]
    async fn analysis_api_end_to_end() {
        use std::time::{Duration, Instant};

        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ffi-an-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tree = dir.join("tree");
        std::fs::create_dir_all(tree.join("docs/two")).unwrap();
        std::fs::create_dir_all(tree.join("app/.cache")).unwrap();
        std::fs::write(tree.join("docs/one.bin"), vec![b'A'; 200]).unwrap();
        std::fs::write(tree.join("docs/two/one_copy.bin"), vec![b'A'; 200]).unwrap();
        std::fs::write(tree.join("app/.cache/blob.bin"), vec![b'B'; 200]).unwrap();
        std::fs::write(tree.join("video.mp4"), vec![b'V'; 1500]).unwrap();
        let db = dir.join("spacepilot.db").to_string_lossy().into_owned();

        let id = start_scan(db.clone(), vec![tree.to_string_lossy().into_owned()], None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let s = get_scan_snapshot(id.clone()).expect("task registered");
            if task_manager::status::is_terminal(&s.status) {
                break;
            }
            assert!(Instant::now() < deadline, "scan stuck: {s:?}");
            std::thread::sleep(Duration::from_millis(5));
        }

        let summary = run_analysis(db.clone(), id.clone(), Some(1), Some(1024))
            .await
            .unwrap();
        assert_eq!(summary.files_hashed, 3, "200B 组三个文件都算哈希");
        assert_eq!(summary.duplicate_groups, 1);
        assert_eq!(summary.wasted_bytes, 200);
        assert_eq!(
            summary.rule_candidates, 1,
            "app/.cache/blob.bin 命中缓存规则"
        );
        assert_eq!(summary.duplicate_candidates, 1);
        assert_eq!(summary.large_candidates, 1, "video.mp4 1500B ≥ 1KiB 阈值");
        assert_eq!(summary.candidates_total, 3);

        let top = get_large_files(
            db.clone(),
            id.clone(),
            None,
            Some(2),
            Some("size_desc".into()),
        )
        .await
        .unwrap();
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "video.mp4");

        let stats = get_category_stats(db.clone(), id.clone()).await.unwrap();
        let total: i64 = stats.iter().map(|s| s.total_bytes).sum();
        assert_eq!(total, 200 * 3 + 1500);
        assert!(stats.iter().any(|s| s.file_type == "video"));

        let groups = get_duplicate_groups(db.clone(), id.clone(), None)
            .await
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members.len(), 2);
        assert_eq!(
            groups[0]
                .members
                .iter()
                .filter(|m| m.keep_recommended)
                .count(),
            1,
            "恰好一个保留建议"
        );
        assert_eq!(groups[0].hash_prefix.len(), 12);

        let dups =
            get_cleanup_candidates(db.clone(), id.clone(), Some("duplicate_file".into()), None)
                .await
                .unwrap();
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].risk_level, "low");
        assert!(dups[0]
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("sha256"));

        // 重跑 = 增量：哈希零重算，结果不变。
        let second = run_analysis(db.clone(), id.clone(), Some(1), Some(1024))
            .await
            .unwrap();
        assert_eq!(second.files_hashed, 0);
        assert_eq!(second.hashes_reused, 3);

        let err = run_analysis(db.clone(), "ghost".into(), None, None)
            .await
            .unwrap_err();
        assert!(err.contains("not found"), "实得: {err}");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}

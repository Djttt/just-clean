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
        assert_eq!(first.applied_migrations, vec![1]);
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
}

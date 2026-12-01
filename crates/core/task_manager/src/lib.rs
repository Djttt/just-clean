//! 扫描任务生命周期（Sprint 1）：后台线程 + 暂停/继续/取消 + 进度快照 + 入库。
//!
//! 设计对应 Claude.md §3.3：
//! - 每个扫描任务独立 `scan_id`（UUID），互不影响；
//! - 扫描线程内部消费 scanner 的批量事件：文件批 → SQLite 事务，
//!   进度事件 → 共享快照（UI 每 100–300ms 轮询 [`TaskManager::snapshot`]）；
//! - 任务状态机（§2 F02）：queued → running ⇄ paused → cancelling →
//!   cancelled / completed（DB 异常 → failed）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use database::scan_store::FileEntryRow;
use scanner::{ScanControl, ScanEvent, ScanFinish, ScanRequest, ScannedEntry};

/// 任务状态字符串（与 scan_tasks.status 列取值一致）。
pub mod status {
    pub const QUEUED: &str = "queued";
    pub const RUNNING: &str = "running";
    pub const PAUSED: &str = "paused";
    pub const CANCELLING: &str = "cancelling";
    pub const CANCELLED: &str = "cancelled";
    pub const COMPLETED: &str = "completed";
    pub const FAILED: &str = "failed";

    /// 终态：不会再变化，UI 可停止轮询。
    pub fn is_terminal(s: &str) -> bool {
        matches!(s, CANCELLED | COMPLETED | FAILED)
    }
}

pub type TaskId = String;

#[derive(Debug, thiserror::Error)]
pub enum TaskError {
    #[error("task not found: {0}")]
    NotFound(String),
    #[error("scan roots must not be empty")]
    EmptyRoots,
    #[error("scan root does not exist: {0}")]
    RootNotFound(String),
    #[error("database error: {0}")]
    Db(String),
}

/// 一次扫描的启动配置。
#[derive(Debug, Clone)]
pub struct StartConfig {
    pub roots: Vec<PathBuf>,
    pub max_depth: Option<usize>,
    pub include_hidden: bool,
}

impl Default for StartConfig {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            max_depth: None,
            include_hidden: true,
        }
    }
}

/// UI 轮询用的任务快照（克隆廉价，全部是普通数据）。
#[derive(Debug, Clone)]
pub struct ScanSnapshot {
    pub task_id: TaskId,
    pub roots: Vec<String>,
    pub status: String,
    pub files_scanned: u64,
    pub dirs_scanned: u64,
    pub bytes_scanned: u64,
    pub errors_count: u64,
    pub current_path: Option<String>,
    /// 出错路径样本（最多几条，供 UI 诊断）。
    pub error_samples: Vec<String>,
}

struct TaskSlot {
    control: ScanControl,
    snapshot: Arc<Mutex<ScanSnapshot>>,
}

/// 运行中的扫描任务注册表。克隆/共享 `Arc` 不是必需——FFI 层放一个全局实例即可。
#[derive(Default)]
pub struct TaskManager {
    tasks: Mutex<HashMap<TaskId, Arc<TaskSlot>>>,
}

impl TaskManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// 启动后台扫描，立即返回 task id。数据库打开失败会同步返回错误，
    /// 之后的 DB 错误反映在任务状态 `failed` 上。
    pub fn start(&self, db_path: &Path, cfg: StartConfig) -> Result<TaskId, TaskError> {
        if cfg.roots.is_empty() {
            return Err(TaskError::EmptyRoots);
        }
        for r in &cfg.roots {
            if !r.exists() {
                return Err(TaskError::RootNotFound(r.display().to_string()));
            }
        }

        let mut conn = database::open(db_path).map_err(|e| TaskError::Db(e.to_string()))?;
        database::migrate(&conn).map_err(|e| TaskError::Db(e.to_string()))?;

        let task_id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        database::scan_store::insert_scan_task(&conn, &task_id, status::QUEUED, None, now)
            .map_err(|e| TaskError::Db(e.to_string()))?;
        for r in &cfg.roots {
            database::scan_store::insert_scan_root(
                &conn,
                &task_id,
                &r.to_string_lossy(),
                "granted",
                now,
            )
            .map_err(|e| TaskError::Db(e.to_string()))?;
        }

        let snapshot = Arc::new(Mutex::new(ScanSnapshot {
            task_id: task_id.clone(),
            roots: cfg
                .roots
                .iter()
                .map(|r| r.to_string_lossy().into_owned())
                .collect(),
            status: status::QUEUED.to_string(),
            files_scanned: 0,
            dirs_scanned: 0,
            bytes_scanned: 0,
            errors_count: 0,
            current_path: None,
            error_samples: Vec::new(),
        }));
        let slot = Arc::new(TaskSlot {
            control: ScanControl::new(),
            snapshot: snapshot.clone(),
        });
        self.tasks
            .lock()
            .unwrap()
            .insert(task_id.clone(), slot.clone());

        let thread_task_id = task_id.clone();
        std::thread::spawn(move || {
            // 扫描线程 panic 也必须把状态落到 failed，而不是永远 running。
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_scan(&mut conn, &thread_task_id, &cfg, &slot.control, &snapshot)
            }));
            let final_status = match result {
                Ok(Ok(())) => return,
                Ok(Err(msg)) => Some(msg),
                Err(_) => Some("scanner panicked".to_string()),
            };
            let mut s = snapshot.lock().unwrap();
            s.status = status::FAILED.into();
            if s.error_samples.len() < scanner::engine::ERROR_SAMPLES {
                s.error_samples.push(final_status.unwrap());
            }
        });

        Ok(task_id)
    }

    pub fn pause(&self, id: &str) -> Result<(), TaskError> {
        let slot = self.slot(id)?;
        slot.control.pause();
        self.with_snapshot(id, |s| {
            if s.status == status::RUNNING || s.status == status::QUEUED {
                s.status = status::PAUSED.into();
            }
        });
        Ok(())
    }

    pub fn resume(&self, id: &str) -> Result<(), TaskError> {
        let slot = self.slot(id)?;
        slot.control.resume();
        self.with_snapshot(id, |s| {
            if s.status == status::PAUSED {
                s.status = status::RUNNING.into();
            }
        });
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<(), TaskError> {
        let slot = self.slot(id)?;
        slot.control.cancel();
        self.with_snapshot(id, |s| {
            if !status::is_terminal(&s.status) {
                s.status = status::CANCELLING.into();
            }
        });
        Ok(())
    }

    pub fn snapshot(&self, id: &str) -> Option<ScanSnapshot> {
        self.slot(id)
            .ok()
            .map(|s| s.snapshot.lock().unwrap().clone())
    }

    pub fn task_ids(&self) -> Vec<TaskId> {
        let mut ids: Vec<TaskId> = self.tasks.lock().unwrap().keys().cloned().collect();
        ids.sort();
        ids
    }

    fn slot(&self, id: &str) -> Result<Arc<TaskSlot>, TaskError> {
        self.tasks
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| TaskError::NotFound(id.to_string()))
    }

    fn with_snapshot(&self, id: &str, f: impl FnOnce(&mut ScanSnapshot)) {
        if let Ok(slot) = self.slot(id) {
            f(&mut slot.snapshot.lock().unwrap());
        }
    }
}

/// 扫描线程主体：事件 → 批量入库 + 快照更新；收尾 UPDATE scan_tasks。
fn run_scan(
    conn: &mut rusqlite::Connection,
    task_id: &str,
    cfg: &StartConfig,
    control: &ScanControl,
    snapshot: &Arc<Mutex<ScanSnapshot>>,
) -> Result<(), String> {
    {
        // 不覆盖取消/暂停先到的情况（UI 在 start 返回前就按了按钮）。
        let mut s = snapshot.lock().unwrap();
        if s.status == status::QUEUED {
            s.status = status::RUNNING.into();
        }
    }
    let started_at = now_ms();
    database::scan_store::insert_scan_task_started(conn, task_id, started_at)
        .map_err(|e| e.to_string())?;

    let req = ScanRequest {
        roots: cfg.roots.clone(),
        max_depth: cfg.max_depth,
        include_hidden: cfg.include_hidden,
    };
    let mut db_err: Option<String> = None;
    let outcome = scanner::scan(&req, control, &mut |ev| match ev {
        ScanEvent::Entries(items) => {
            if db_err.is_some() {
                return;
            }
            let rows: Vec<FileEntryRow> = items.iter().map(to_row).collect();
            if let Err(e) = database::scan_store::insert_files_batch(conn, task_id, &rows, now_ms())
            {
                db_err = Some(format!("sqlite batch failed: {e}"));
                control.cancel(); // 入库失败就终止扫描，避免内存堆积
            }
        }
        ScanEvent::Progress(p) => {
            let mut s = snapshot.lock().unwrap();
            s.files_scanned = p.files_scanned;
            s.dirs_scanned = p.dirs_scanned;
            s.bytes_scanned = p.bytes_scanned;
            s.errors_count = p.errors_count;
            s.current_path = p.current_path;
        }
    });

    if let Some(e) = db_err {
        return Err(e);
    }
    let final_status = match outcome.finish {
        ScanFinish::Completed => status::COMPLETED,
        ScanFinish::Cancelled => status::CANCELLED,
    };
    database::scan_store::finish_scan_task(
        conn,
        task_id,
        final_status,
        outcome.files_scanned as i64,
        outcome.bytes_scanned as i64,
        outcome.errors_count as i64,
        now_ms(),
    )
    .map_err(|e| e.to_string())?;

    let mut s = snapshot.lock().unwrap();
    s.status = final_status.into();
    s.files_scanned = outcome.files_scanned;
    s.dirs_scanned = outcome.dirs_scanned;
    s.bytes_scanned = outcome.bytes_scanned;
    s.errors_count = outcome.errors_count;
    s.current_path = None;
    s.error_samples = outcome.error_samples.clone();
    Ok(())
}

fn to_row(e: &ScannedEntry) -> FileEntryRow {
    FileEntryRow {
        path: e.path.clone(),
        name: e.name.clone(),
        extension: e.extension.clone(),
        mime_type: e.mime_type.clone(),
        file_type: e.file_type.clone(),
        size_bytes: e.size_bytes as i64,
        created_at: e.created_at,
        modified_at: e.modified_at,
        accessed_at: e.accessed_at,
        device_id: e.device_id.clone(),
        file_id: e.file_id.clone(),
        is_directory: e.is_directory,
        is_symlink: e.is_symlink,
        is_hidden: e.is_hidden,
    }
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
    use std::fs;
    use std::time::{Duration, Instant};

    /// 与 scanner 测试同构的小树；tag 保证并发测试互不干扰。
    fn sample_tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("jc-tm-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub/deep")).unwrap();
        fs::write(root.join("a.txt"), vec![b'x'; 100]).unwrap();
        fs::write(root.join(".hidden"), vec![b'x'; 7]).unwrap();
        fs::write(root.join("sub/b.bin"), vec![b'x'; 250]).unwrap();
        fs::write(root.join("sub/deep/c.jpg"), vec![b'x'; 50]).unwrap();
        root
    }

    fn temp_db(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("jc-tm-{tag}-{}.db", std::process::id()))
    }

    fn wait_terminal(m: &TaskManager, id: &str) -> ScanSnapshot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let snap = m.snapshot(id).expect("task registered");
            if status::is_terminal(&snap.status) {
                return snap;
            }
            assert!(Instant::now() < deadline, "scan did not finish in time");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn full_scan_completes_and_persists() {
        let tree = sample_tree("full");
        let db = temp_db("full");
        let _ = fs::remove_file(&db);
        let m = TaskManager::new();

        let id = m
            .start(
                &db,
                StartConfig {
                    roots: vec![tree.clone()],
                    max_depth: None,
                    include_hidden: true,
                },
            )
            .unwrap();
        let snap = wait_terminal(&m, &id);
        assert_eq!(snap.status, status::COMPLETED);
        assert_eq!(snap.files_scanned, 4);
        assert_eq!(snap.dirs_scanned, 3);
        assert_eq!(snap.bytes_scanned, 407);
        assert_eq!(snap.roots, vec![tree.to_string_lossy().into_owned()]);

        // 核对数据库行。
        let conn = database::open(&db).unwrap();
        let task = database::scan_store::fetch_scan_task(&conn, &id)
            .unwrap()
            .unwrap();
        assert_eq!(task.status, "completed");
        assert_eq!(task.files_scanned, 4);
        assert_eq!(task.bytes_scanned, 407);
        // 4 文件 + 3 目录（此测试树无符号链接）。
        assert_eq!(
            database::scan_store::count_file_entries(&conn, &id).unwrap(),
            7
        );
        assert_eq!(
            database::scan_store::count_scan_roots(&conn, &id).unwrap(),
            1
        );

        // 类型识别已随元数据入库（c.jpg = image）。
        let images: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_entries WHERE scan_task_id=?1 AND file_type='image'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(images, 1);
        let started: i64 = conn
            .query_row(
                "SELECT started_at FROM scan_tasks WHERE id=?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(started > 0, "started_at 应在运行时补写");

        fs::remove_dir_all(&tree).unwrap();
        fs::remove_file(&db).unwrap();
    }

    #[test]
    fn paused_scan_waits_then_resumes_to_completion() {
        let tree = sample_tree("pause");
        let db = temp_db("pause");
        let _ = fs::remove_file(&db);
        let m = TaskManager::new();
        let id = m
            .start(
                &db,
                StartConfig {
                    roots: vec![tree.clone()],
                    ..Default::default()
                },
            )
            .unwrap();

        m.pause(&id).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        // 暂停应生效（除非扫描太快已到终态）。
        let mid = m.snapshot(&id).unwrap();
        if !status::is_terminal(&mid.status) {
            assert_eq!(mid.status, status::PAUSED);
        }
        m.resume(&id).unwrap();
        let snap = wait_terminal(&m, &id);
        assert_eq!(snap.status, status::COMPLETED);
        assert_eq!(snap.files_scanned, 4, "暂停/继续不应丢数据");

        fs::remove_dir_all(&tree).unwrap();
        fs::remove_file(&db).unwrap();
    }

    #[test]
    fn cancel_ends_task_as_cancelled() {
        let tree = sample_tree("cancel");
        let db = temp_db("cancel");
        let _ = fs::remove_file(&db);
        let m = TaskManager::new();
        let id = m
            .start(
                &db,
                StartConfig {
                    roots: vec![tree.clone()],
                    ..Default::default()
                },
            )
            .unwrap();
        m.cancel(&id).unwrap();
        let snap = wait_terminal(&m, &id);
        assert!(
            matches!(snap.status.as_str(), status::CANCELLED | status::COMPLETED),
            "小树可能先完成，但必须是终态，实得 {}",
            snap.status
        );

        fs::remove_dir_all(&tree).unwrap();
        fs::remove_file(&db).unwrap();
    }

    #[test]
    fn input_validation() {
        let m = TaskManager::new();
        let db = temp_db("valid");
        assert!(matches!(
            m.start(&db, StartConfig::default()),
            Err(TaskError::EmptyRoots)
        ));
        assert!(matches!(
            m.start(
                &db,
                StartConfig {
                    roots: vec!["/definitely/missing/xyz".into()],
                    ..Default::default()
                }
            ),
            Err(TaskError::RootNotFound(_))
        ));
        assert!(matches!(m.pause("nope"), Err(TaskError::NotFound(_))));
        assert!(m.snapshot("nope").is_none());
        let _ = fs::remove_file(&db);
    }
}

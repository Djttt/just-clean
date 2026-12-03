//! 清理计划与执行（Sprint 3，Claude.md §3 Verify & Audit、§7.4）。
//!
//! 核心原则：规则/AI 永不删文件。执行器只接受**用户明确勾选并确认**
//! （`confirm = true`）的候选，逐项校验（风险等级、禁止目录、文件身份
//! size+mtime+inode），移入隔离区并记录操作日志，可随时恢复。

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use database::cleanup_store::{self, CandidateCheckRow};
use rusqlite::Connection;
use thiserror::Error;

/// 移入隔离区（默认模式；彻底删除 = purge 隔离项）。
pub const ACTION_QUARANTINE: &str = "quarantine";
/// 移入系统回收站（Sprint 6：macOS Trash / Windows Recycle Bin / Linux freedesktop）。
/// 恢复与 purge 由系统 UI 负责，本应用的隔离区页只展示。
pub const ACTION_NATIVE_TRASH: &str = "native_trash";

/// 清理方式（用户级设置 `cleanup.mode`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupMode {
    /// 自家隔离区：可恢复、可彻底删除（默认）。
    Quarantine,
    /// 系统回收站：记录 status="trashed"、quarantine_path=NULL。
    NativeTrash,
}

impl CleanupMode {
    pub fn as_str(self) -> &'static str {
        match self {
            CleanupMode::Quarantine => ACTION_QUARANTINE,
            CleanupMode::NativeTrash => ACTION_NATIVE_TRASH,
        }
    }

    /// 隔离项 / 候选 / 计划项的行内状态。
    fn item_status(self) -> &'static str {
        match self {
            CleanupMode::Quarantine => "quarantined",
            CleanupMode::NativeTrash => "trashed",
        }
    }

    /// 宽松解析（空串 = 默认隔离区）；未知值返回 None 由调用方报错。
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "" | "quarantine" => Some(CleanupMode::Quarantine),
            "native_trash" | "trash" | "recycle_bin" => Some(CleanupMode::NativeTrash),
            _ => None,
        }
    }
}

#[derive(Debug, Error)]
pub enum CleanError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("清理必须经用户确认（confirm = true）")]
    NotConfirmed,
    #[error("没有可清理的项（未勾选或全部被过滤）")]
    NothingToClean,
    #[error("校验失败: {0}")]
    Rejected(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    Store(#[from] database::DbError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

// ============ 禁止目录规则 ============

/// 禁止清理的系统目录前缀（规范化后小写、正斜杠）。
const FORBIDDEN_PREFIXES: &[&str] = &[
    "/system/",
    "/usr/",
    "/bin/",
    "/sbin/",
    "/lib/",
    "/lib64/",
    "/etc/",
    "/boot/",
    "/dev/",
    "/proc/",
    "/sys/",
    "/private/system/",
    "/private/var/db/",
    "/windows/",
    "/program files/",
    "/program files (x86)/",
    "c:/windows/",
    "c:/program files/",
    "c:/program files (x86)/",
];

fn normalize_path(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

/// 路径是否位于禁止清理目录；命中返回该目录前缀。
pub fn forbidden_reason(path: &str) -> Option<&'static str> {
    let n = normalize_path(path);
    FORBIDDEN_PREFIXES
        .iter()
        .find(|p| n.starts_with(**p))
        .copied()
}

// ============ 计划预览 ============

#[derive(Debug, Clone)]
pub struct PlanPreviewItem {
    pub candidate_id: String,
    pub path: String,
    pub name: String,
    pub risk_level: String,
    pub estimated_bytes: i64,
    pub include: bool,
    pub reject_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlanPreview {
    pub items: Vec<PlanPreviewItem>,
    pub included_count: usize,
    pub rejected_count: usize,
    /// 仅统计 `include == true` 的估算字节。
    pub estimated_bytes: i64,
}

/// 策略校验（建计划时过滤，用户确认的就是这批）：候选状态、风险
/// 等级、禁止目录。这些不会因为「预览到执行的间隙」而改变。
fn policy_reason(row: &CandidateCheckRow) -> Option<String> {
    if row.status != "pending" {
        return Some(format!("候选已处理（状态 {}），无需重复清理", row.status));
    }
    if row.risk_level == "blocked" {
        return Some("风险等级为「禁止」，不允许自动清理".into());
    }
    if let Some(dir) = forbidden_reason(&row.path) {
        return Some(format!("位于禁止清理目录 {dir}"));
    }
    None
}

/// 身份校验（文件身份 = size + mtime + inode，Claude.md §3）：
/// 预览展示原因，执行时再跑一次，捕捉计划之后的外部改动。
fn identity_reason(row: &CandidateCheckRow) -> Option<String> {
    let Ok(meta) = fs::metadata(&row.path) else {
        return Some("文件已不存在".into());
    };
    if meta.is_dir() {
        return Some("不是普通文件".into());
    }
    if meta.len() as i64 != row.entry_size {
        return Some(format!(
            "扫描后大小已变化（{} → {} 字节）",
            row.entry_size,
            meta.len()
        ));
    }
    if let Some(want) = row.entry_modified_at {
        let have = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64);
        if have != Some(want) {
            return Some("扫描后文件已被修改（mtime 不同）".into());
        }
    }
    #[cfg(unix)]
    if let Some(want) = row.file_id.as_deref() {
        use std::os::unix::fs::MetadataExt;
        if meta.ino().to_string() != want {
            return Some("文件身份已变化（inode 不同）".into());
        }
    }
    None
}

/// 预览用完整校验 = 策略 + 身份。
fn reject_reason(row: &CandidateCheckRow) -> Option<String> {
    policy_reason(row).or_else(|| identity_reason(row))
}

fn fetch_wanted(
    conn: &Connection,
    task_id: &str,
    candidate_ids: &[String],
) -> Result<Vec<CandidateCheckRow>, CleanError> {
    let all = cleanup_store::fetch_candidates_for_validation(conn, task_id)?;
    let want: HashSet<&str> = candidate_ids.iter().map(String::as_str).collect();
    let rows: Vec<CandidateCheckRow> = all
        .into_iter()
        .filter(|r| want.contains(r.candidate_id.as_str()))
        .collect();
    let found: HashSet<&str> = rows.iter().map(|r| r.candidate_id.as_str()).collect();
    if let Some(missing) = want.iter().find(|w| !found.contains(*w)) {
        return Err(CleanError::NotFound(format!("候选 {missing}")));
    }
    Ok(rows)
}

/// 生成清理计划预览（只读，不写库）：UI 据此弹确认框。
pub fn preview(
    conn: &Connection,
    task_id: &str,
    candidate_ids: &[String],
) -> Result<PlanPreview, CleanError> {
    let rows = fetch_wanted(conn, task_id, candidate_ids)?;
    let mut items = Vec::with_capacity(rows.len());
    let mut estimated = 0i64;
    for row in &rows {
        let reason = reject_reason(row);
        let include = reason.is_none();
        if include {
            estimated += row.estimated_bytes;
        }
        items.push(PlanPreviewItem {
            candidate_id: row.candidate_id.clone(),
            path: row.path.clone(),
            name: row.name.clone(),
            risk_level: row.risk_level.clone(),
            estimated_bytes: row.estimated_bytes,
            include,
            reject_reason: reason,
        });
    }
    let included_count = items.iter().filter(|i| i.include).count();
    Ok(PlanPreview {
        rejected_count: items.len() - included_count,
        included_count,
        estimated_bytes: estimated,
        items,
    })
}

// ============ 执行 ============

#[derive(Debug, Clone)]
pub struct Failure {
    pub candidate_id: String,
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone)]
pub struct Execution {
    pub plan_id: String,
    pub operation_id: String,
    /// quarantine | native_trash
    pub operation_type: String,
    /// completed | partial | failed
    pub status: String,
    pub quarantined_count: usize,
    pub failed_count: usize,
    pub actual_bytes: i64,
    pub failures: Vec<Failure>,
}

/// 执行清理（默认隔离区模式，Sprint 3 语义）：见 [`execute_with_mode`]。
pub fn execute(
    conn: &mut Connection,
    task_id: &str,
    candidate_ids: &[String],
    quarantine_root: &Path,
    confirm: bool,
) -> Result<Execution, CleanError> {
    execute_with_mode(
        conn,
        task_id,
        candidate_ids,
        quarantine_root,
        CleanupMode::Quarantine,
        confirm,
    )
}

/// 按清理方式执行（系统回收站用真实 `SystemTrash`）。
pub fn execute_with_mode(
    conn: &mut Connection,
    task_id: &str,
    candidate_ids: &[String],
    quarantine_root: &Path,
    mode: CleanupMode,
    confirm: bool,
) -> Result<Execution, CleanError> {
    execute_with(
        conn,
        task_id,
        candidate_ids,
        quarantine_root,
        mode,
        &quarantine::SystemTrash,
        confirm,
    )
}

/// 持久化计划（confirmed）+ 操作日志（running），逐项「再校验 → 记录哈希 →
/// 移入隔离区/系统回收站 → 落库」。单项失败不中断整批，最终按结果收敛为
/// completed / partial / failed。`mover` 注入式，测试不碰真实回收站。
pub fn execute_with(
    conn: &mut Connection,
    task_id: &str,
    candidate_ids: &[String],
    quarantine_root: &Path,
    mode: CleanupMode,
    mover: &dyn quarantine::TrashMover,
    confirm: bool,
) -> Result<Execution, CleanError> {
    if !confirm {
        return Err(CleanError::NotConfirmed);
    }
    let rows = fetch_wanted(conn, task_id, candidate_ids)?;
    // 计划只按策略过滤（状态/风险/禁区）；身份问题在执行时逐项复核，
    // 失败计入 partial + 失败列表，绝不静默丢项。
    let included: Vec<&CandidateCheckRow> =
        rows.iter().filter(|r| policy_reason(r).is_none()).collect();
    if included.is_empty() {
        return Err(CleanError::NothingToClean);
    }
    let estimated: i64 = included.iter().map(|r| r.estimated_bytes).sum();

    let plan_id = uuid::Uuid::new_v4().to_string();
    let operation_id = uuid::Uuid::new_v4().to_string();
    let now = now_ms();
    {
        let tx = conn.transaction()?;
        cleanup_store::insert_plan(
            &tx,
            &plan_id,
            task_id,
            "confirmed",
            estimated,
            Some(now),
            now,
        )?;
        for row in &included {
            cleanup_store::insert_plan_item(
                &tx,
                &uuid::Uuid::new_v4().to_string(),
                &plan_id,
                &row.candidate_id,
                mode.as_str(),
                "pending",
            )?;
        }
        cleanup_store::insert_operation(
            &tx,
            &operation_id,
            &plan_id,
            mode.as_str(),
            estimated,
            now,
        )?;
        tx.commit()?;
    }

    let mut quarantined = 0usize;
    let mut actual = 0i64;
    let mut failures: Vec<Failure> = Vec::new();
    for row in &included {
        match quarantine_one(conn, &operation_id, &plan_id, row, quarantine_root, mode, mover) {
            Ok(bytes) => {
                quarantined += 1;
                actual += bytes;
            }
            Err(e) => {
                cleanup_store::update_plan_item_status(conn, &plan_id, &row.candidate_id, "failed")
                    .ok();
                failures.push(Failure {
                    candidate_id: row.candidate_id.clone(),
                    path: row.path.clone(),
                    error: e.to_string(),
                });
            }
        }
    }

    let status = if failures.is_empty() {
        "completed"
    } else if quarantined > 0 {
        "partial"
    } else {
        "failed"
    };
    let errors = failures
        .iter()
        .map(|f| format!("{}: {}", f.name(), f.error))
        .collect::<Vec<_>>()
        .join("; ");
    let now2 = now_ms();
    cleanup_store::finish_operation(
        conn,
        &operation_id,
        status,
        actual,
        if errors.is_empty() {
            None
        } else {
            Some(&errors)
        },
        now2,
    )?;
    cleanup_store::update_plan_status(conn, &plan_id, status, Some(now2))?;

    Ok(Execution {
        plan_id,
        operation_id,
        operation_type: mode.as_str().to_string(),
        status: status.to_string(),
        quarantined_count: quarantined,
        failed_count: failures.len(),
        actual_bytes: actual,
        failures,
    })
}

impl Failure {
    fn name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.clone())
    }
}

/// 单个候选：校验 → 哈希 → 移动 → 原子落库。返回实际隔离字节。
/// 移动成功但落库前崩溃会留下「隔离目录里有文件、库里无记录」的孤儿，
/// 由隔离区一致性检查（Sprint 7）兜底；本函数保证不会反向丢文件。
fn quarantine_one(
    conn: &mut Connection,
    operation_id: &str,
    plan_id: &str,
    row: &CandidateCheckRow,
    quarantine_root: &Path,
    mode: CleanupMode,
    mover: &dyn quarantine::TrashMover,
) -> Result<i64, CleanError> {
    if let Some(r) = reject_reason(row) {
        return Err(CleanError::Rejected(r));
    }
    let hash = duplicate::sha256_file(Path::new(&row.path))?;
    let item_id = uuid::Uuid::new_v4().to_string();
    // 物理搬运（先移动后落库；崩溃孤儿语义两种模式一致）。
    let q_path: Option<PathBuf> = match mode {
        CleanupMode::Quarantine => {
            Some(quarantine::quarantine_file(Path::new(&row.path), quarantine_root, &item_id)?)
        }
        CleanupMode::NativeTrash => {
            mover
                .move_to_trash(Path::new(&row.path))
                .map_err(std::io::Error::other)?;
            None // 去处由系统回收站接管，本应用不记录路径。
        }
    };
    let status = mode.item_status();
    let now = now_ms();
    let tx = conn.transaction()?;
    cleanup_store::insert_quarantine_item(
        &tx,
        &item_id,
        operation_id,
        &row.path,
        q_path.as_ref().map(|p| p.to_string_lossy().into_owned()).as_deref(),
        row.entry_size,
        Some(&hash),
        row.file_entry_id.as_deref(),
        status,
        now,
    )?;
    cleanup_store::update_plan_item_status(&tx, plan_id, &row.candidate_id, status)?;
    cleanup_store::update_candidate_status(&tx, &row.candidate_id, status);
    tx.commit()?;
    Ok(row.entry_size)
}

// ============ 恢复 / 彻底删除 ============

/// 从隔离区恢复文件。哈希校验失败或原位置被占 → 拒绝，隔离文件不动。
pub fn restore(
    conn: &mut Connection,
    item_id: &str,
) -> Result<cleanup_store::QuarantineRow, CleanError> {
    let row = cleanup_store::get_quarantine_item(conn, item_id)?
        .ok_or_else(|| CleanError::NotFound(format!("隔离项 {item_id}")))?;
    if row.status == "trashed" {
        return Err(CleanError::Rejected(
            "文件在系统回收站中，请在系统回收站里恢复".into(),
        ));
    }
    if row.status != "quarantined" {
        return Err(CleanError::Rejected(format!(
            "隔离项状态为 {}，不能恢复",
            row.status
        )));
    }
    let q_path = row
        .quarantine_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| CleanError::Rejected("缺少隔离路径".into()))?;
    if !q_path.exists() {
        return Err(CleanError::Rejected("隔离文件已丢失".into()));
    }
    if !quarantine::verify_hash(&q_path, row.file_hash.as_deref())? {
        return Err(CleanError::Rejected(
            "隔离文件哈希校验失败，拒绝恢复".into(),
        ));
    }
    quarantine::restore_file(&q_path, Path::new(&row.original_path)).map_err(|e| {
        if e.kind() == ErrorKind::AlreadyExists {
            CleanError::Rejected(format!("原位置已有文件，未恢复: {}", row.original_path))
        } else {
            CleanError::Io(e)
        }
    })?;
    cleanup_store::update_quarantine_status(conn, item_id, "restored", Some(now_ms()))?;
    if let Some(entry) = row.original_file_id.as_deref() {
        cleanup_store::update_candidates_status_for_entry(conn, entry, "pending");
    }
    cleanup_store::get_quarantine_item(conn, item_id)?
        .ok_or_else(|| CleanError::NotFound(format!("隔离项 {item_id}")))
}

/// 彻底删除隔离文件（用户明确操作；同样先过哈希校验）。
pub fn purge(
    conn: &mut Connection,
    item_id: &str,
) -> Result<cleanup_store::QuarantineRow, CleanError> {
    let row = cleanup_store::get_quarantine_item(conn, item_id)?
        .ok_or_else(|| CleanError::NotFound(format!("隔离项 {item_id}")))?;
    if row.status == "trashed" {
        return Err(CleanError::Rejected(
            "文件已在系统回收站，无需在这里删除".into(),
        ));
    }
    if row.status != "quarantined" {
        return Err(CleanError::Rejected(format!(
            "隔离项状态为 {}，不能删除",
            row.status
        )));
    }
    let q_path = row
        .quarantine_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| CleanError::Rejected("缺少隔离路径".into()))?;
    if !q_path.exists() {
        return Err(CleanError::Rejected("隔离文件已丢失".into()));
    }
    if !quarantine::verify_hash(&q_path, row.file_hash.as_deref())? {
        return Err(CleanError::Rejected("哈希校验失败，拒绝删除".into()));
    }
    quarantine::purge_file(&q_path)?;
    cleanup_store::update_quarantine_status(conn, item_id, "purged", None)?;
    cleanup_store::get_quarantine_item(conn, item_id)?
        .ok_or_else(|| CleanError::NotFound(format!("隔离项 {item_id}")))
}

/// 隔离区列表（`status = None` 全部）。
pub fn list_quarantine(
    conn: &Connection,
    status: Option<&str>,
    limit: i64,
) -> Result<Vec<cleanup_store::QuarantineRow>, CleanError> {
    Ok(cleanup_store::fetch_quarantine_items(conn, status, limit)?)
}

/// 操作日志列表。
pub fn list_operations(
    conn: &Connection,
    limit: i64,
) -> Result<Vec<cleanup_store::OperationRow>, CleanError> {
    Ok(cleanup_store::list_operations(conn, limit)?)
}

// ============ 一致性检查（Sprint 7） ============

/// 隔离区 / 数据库 / 操作日志三方对账结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsistencyReport {
    /// 隔离目录里存在、但数据库没有任何行引用的文件（崩溃孤儿）。
    pub orphan_files: Vec<String>,
    /// status=quarantined 的行，但隔离路径文件已丢失。
    pub missing_files: Vec<String>,
    /// 仍处于 running 的操作（执行中途崩溃，未 finish_operation）。
    pub stale_operations: Vec<String>,
}

impl ConsistencyReport {
    pub fn is_clean(&self) -> bool {
        self.orphan_files.is_empty()
            && self.missing_files.is_empty()
            && self.stale_operations.is_empty()
    }
}

/// 对账（quarantine_one「先移动后落库」留下的孤儿，以及崩溃时未收尾的
/// running 操作）。只读，不自动清理——报告给用户，处置由后续版本决定。
pub fn consistency_check(
    conn: &Connection,
    quarantine_root: &Path,
) -> Result<ConsistencyReport, CleanError> {
    let mut report = ConsistencyReport::default();

    // 1) 孤儿文件：目录里没人引用。
    let referenced: HashSet<String> = cleanup_store::referenced_quarantine_paths(conn)?
        .into_iter()
        .collect();
    if quarantine_root.exists() {
        let mut entries: Vec<String> = fs::read_dir(quarantine_root)?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .map(|e| e.path().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        report.orphan_files = entries
            .into_iter()
            .filter(|p| !referenced.contains(p))
            .collect();
    }

    // 2) 丢失的隔离中文件。
    for row in cleanup_store::fetch_quarantine_items(conn, Some("quarantined"), 1000)? {
        let missing = match row.quarantine_path.as_deref() {
            None => true,
            Some(p) => !Path::new(p).exists(),
        };
        if missing {
            report.missing_files.push(format!("{} ({})", row.original_path, row.id));
        }
    }

    // 3) 崩溃残留的 running 操作。
    report.stale_operations = cleanup_store::running_operations(conn)?;
    report.stale_operations.sort();

    Ok(report)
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
    use std::collections::HashMap;

    /// 建一棵测试树 + 一个带候选的已完成任务，返回 (root, conn, task_id)。
    /// 树放在 crate 自己的 target/ 下（/tmp 会被 unix-tmp 规则命中）。
    fn fixture(tag: &str) -> (PathBuf, Connection) {
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-cl-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("tree/.cache")).unwrap();
        fs::create_dir_all(root.join("tree/docs")).unwrap();
        let db = root.join("spacepilot.db");
        let conn = database::open(&db).unwrap();
        database::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO disks (id, mount_point, filesystem, platform, updated_at)
             VALUES ('d1', '/', 'ext4', 'linux', 1)",
            [],
        )
        .unwrap();
        (root, conn)
    }

    /// 手工插一个已完成任务 + 文件条目 + 候选；返回候选 id。
    fn add_candidate(
        conn: &Connection,
        task: &str,
        n: usize,
        path: &str,
        size: i64,
        category: &str,
        risk: &str,
    ) -> String {
        let fid = format!("f{n}");
        let cid = format!("c{n}");
        // 允许登记不存在的“历史路径”（如禁区用例的 /usr/lib/x.so）。
        let meta = fs::metadata(path).ok();
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        #[cfg(unix)]
        let ino = {
            use std::os::unix::fs::MetadataExt;
            meta.as_ref()
                .map(|m| m.ino().to_string())
                .unwrap_or_default()
        };
        #[cfg(not(unix))]
        let ino = String::new();
        conn.execute(
            "INSERT INTO file_entries
                (id, scan_task_id, path, name, size_bytes, modified_at, file_id, created_record_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)",
            rusqlite::params![fid, task, path, "", size, mtime, ino],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cleanup_candidates
                (id, scan_task_id, file_entry_id, category, risk_level, estimated_bytes,
                 recommendation, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'review_and_clean', 'pending', 1)",
            rusqlite::params![cid, task, fid, category, risk, size],
        )
        .unwrap();
        cid
    }

    fn new_task(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO scan_tasks (id, disk_id, status, scan_type, created_at)
             VALUES (?1, 'd1', 'completed', 'full', 1)",
            [id],
        )
        .unwrap();
    }

    #[test]
    fn forbidden_rules() {
        assert_eq!(forbidden_reason("/usr/lib/x.so"), Some("/usr/"));
        assert_eq!(forbidden_reason("/System/Library/Foo"), Some("/system/"));
        assert_eq!(
            forbidden_reason("C:\\Windows\\System32\\a.dll"),
            Some("c:/windows/")
        );
        assert_eq!(
            forbidden_reason("C:\\Program Files\\App\\a.exe"),
            Some("c:/program files/")
        );
        assert_eq!(forbidden_reason("/home/u/tmp/x"), None);
        assert_eq!(
            forbidden_reason("/windows_stuff/a.txt"),
            None,
            "前缀必须带斜杠"
        );
        assert_eq!(forbidden_reason("/tmp/x"), None, "/tmp 是清理目标不是禁区");
    }

    #[test]
    fn preview_rejects_blocked_forbidden_and_changed() {
        let (root, conn) = fixture("preview");
        new_task(&conn, "t1");
        let cache = root.join("tree/.cache/blob.bin");
        let doc = root.join("tree/docs/a.bin");
        let moved = root.join("tree/docs/b.bin");
        fs::write(&cache, vec![b'A'; 100]).unwrap();
        fs::write(&doc, vec![b'B'; 200]).unwrap();
        fs::write(&moved, vec![b'C'; 300]).unwrap();

        let c_cache = add_candidate(
            &conn,
            "t1",
            1,
            &cache.to_string_lossy(),
            100,
            "application_cache",
            "low",
        );
        let c_doc = add_candidate(
            &conn,
            "t1",
            2,
            &doc.to_string_lossy(),
            200,
            "large_file",
            "blocked",
        );
        let c_sys = add_candidate(&conn, "t1", 3, "/usr/lib/x.so", 300, "temp_file", "low");
        let c_gone = add_candidate(
            &conn,
            "t1",
            4,
            &moved.to_string_lossy(),
            300,
            "temp_file",
            "low",
        );
        // b.bin 执行前被改大 → 身份校验拒绝。
        fs::write(&moved, vec![b'C'; 999]).unwrap();

        let pv = preview(
            &conn,
            "t1",
            &[
                c_cache.clone(),
                c_doc.clone(),
                c_sys.clone(),
                c_gone.clone(),
            ],
        )
        .unwrap();
        assert_eq!(pv.items.len(), 4);
        assert_eq!(pv.included_count, 1, "只有缓存 blob 可清理");
        assert_eq!(pv.rejected_count, 3);
        assert_eq!(pv.estimated_bytes, 100);
        let by: HashMap<_, _> = pv
            .items
            .iter()
            .map(|i| (i.candidate_id.clone(), i.reject_reason.clone()))
            .collect();
        assert!(by[&c_cache].is_none());
        assert!(by[&c_doc].as_deref().unwrap().contains("禁止"));
        assert!(by[&c_sys].as_deref().unwrap().contains("禁止清理目录"));
        assert!(
            by[&c_gone].as_deref().unwrap().contains("大小"),
            "实得: {by:?}"
        );

        // 未知候选 id → NotFound。
        assert!(matches!(
            preview(&conn, "t1", &["ghost".into()]),
            Err(CleanError::NotFound(_))
        ));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn execute_quarantines_and_logs() {
        let (root, mut conn) = fixture("execute");
        new_task(&conn, "t1");
        let a = root.join("tree/.cache/a.bin");
        let b = root.join("tree/.cache/b.bin");
        fs::write(&a, vec![b'A'; 100]).unwrap();
        fs::write(&b, vec![b'B'; 50]).unwrap();
        let ca = add_candidate(
            &conn,
            "t1",
            1,
            &a.to_string_lossy(),
            100,
            "application_cache",
            "low",
        );
        let cb = add_candidate(
            &conn,
            "t1",
            2,
            &b.to_string_lossy(),
            50,
            "application_cache",
            "low",
        );

        // 未确认 → 拒绝执行（用户确认机制）。
        let err = execute(
            &mut conn,
            "t1",
            &[ca.clone(), cb.clone()],
            &root.join("quarantine"),
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("确认"));

        let ex = execute(
            &mut conn,
            "t1",
            &[ca.clone(), cb.clone()],
            &root.join("quarantine"),
            true,
        )
        .unwrap();
        assert_eq!(ex.status, "completed");
        assert_eq!(ex.quarantined_count, 2);
        assert_eq!(ex.actual_bytes, 150);
        assert!(!a.exists() && !b.exists(), "文件应已移入隔离区");

        let qs = list_quarantine(&conn, Some("quarantined"), 50).unwrap();
        assert_eq!(qs.len(), 2);
        for q in &qs {
            assert_eq!(
                q.file_hash.as_deref().map(str::len),
                Some(64),
                "应记录 sha256"
            );
            assert!(Path::new(q.quarantine_path.as_ref().unwrap()).exists());
            assert!(q.original_file_id.is_some(), "应记录文件条目 id");
        }

        // 候选状态 → quarantined。
        let st: String = conn
            .query_row(
                "SELECT status FROM cleanup_candidates WHERE id=?1",
                [&ca],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(st, "quarantined");

        // 操作日志一条，completed。
        let ops = list_operations(&conn, 10).unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].status, "completed");
        assert_eq!(ops[0].requested_bytes, 150);
        assert_eq!(ops[0].actual_bytes, 150);

        // 全部已隔离 → 再执行为 NothingToClean。
        let err = execute(&mut conn, "t1", &[ca, cb], &root.join("quarantine"), true).unwrap_err();
        assert!(matches!(err, CleanError::NothingToClean), "实得 {err}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn interrupted_batch_continues_and_reports_partial() {
        // 模拟「计划生成后、执行前文件被外部删除」的中断场景。
        let (root, mut conn) = fixture("partial");
        new_task(&conn, "t1");
        let ok1 = root.join("tree/docs/ok1.bin");
        let gone = root.join("tree/docs/gone.bin");
        let ok2 = root.join("tree/docs/ok2.bin");
        fs::write(&ok1, vec![b'1'; 10]).unwrap();
        fs::write(&gone, vec![b'2'; 10]).unwrap();
        fs::write(&ok2, vec![b'3'; 10]).unwrap();
        let c1 = add_candidate(
            &conn,
            "t1",
            1,
            &ok1.to_string_lossy(),
            10,
            "temp_file",
            "low",
        );
        let c2 = add_candidate(
            &conn,
            "t1",
            2,
            &gone.to_string_lossy(),
            10,
            "temp_file",
            "low",
        );
        let c3 = add_candidate(
            &conn,
            "t1",
            3,
            &ok2.to_string_lossy(),
            10,
            "temp_file",
            "low",
        );
        fs::remove_file(&gone).unwrap();

        let ex = execute(
            &mut conn,
            "t1",
            &[c1.clone(), c2.clone(), c3.clone()],
            &root.join("quarantine"),
            true,
        )
        .unwrap();
        assert_eq!(ex.status, "partial");
        assert_eq!(ex.quarantined_count, 2);
        assert_eq!(ex.failed_count, 1);
        assert_eq!(ex.actual_bytes, 20);
        assert!(ex.failures[0].error.contains("不存在"));
        assert!(ok1.exists() == false && ok2.exists() == false);

        // 失败项候选仍 pending，可再次入计划。
        let st: String = conn
            .query_row(
                "SELECT status FROM cleanup_candidates WHERE id=?1",
                [&c2],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(st, "pending");

        // 计划状态 = partial，操作日志带错误信息。
        let ops = list_operations(&conn, 10).unwrap();
        assert_eq!(ops[0].status, "partial");
        assert!(ops[0]
            .error_message
            .as_deref()
            .unwrap()
            .contains("gone.bin"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restore_and_purge_with_guards() {
        let (root, mut conn) = fixture("restore");
        new_task(&conn, "t1");
        let f = root.join("tree/.cache/r.bin");
        fs::write(&f, vec![b'R'; 77]).unwrap();
        let c = add_candidate(
            &conn,
            "t1",
            1,
            &f.to_string_lossy(),
            77,
            "application_cache",
            "low",
        );
        let ex = execute(&mut conn, "t1", &[c], &root.join("quarantine"), true).unwrap();
        let q = list_quarantine(&conn, Some("quarantined"), 10).unwrap();
        assert_eq!(q.len(), 1);
        let qid = q[0].id.clone();

        // 原位置被占 → 拒绝恢复，隔离文件不动。
        fs::write(&f, b"occupant").unwrap();
        let err = restore(&mut conn, &qid).unwrap_err();
        assert!(err.to_string().contains("原位置"), "实得 {err}");
        assert!(Path::new(q[0].quarantine_path.as_ref().unwrap()).exists());
        fs::remove_file(&f).unwrap();

        // 正常恢复：文件回原位，候选回 pending。
        let row = restore(&mut conn, &qid).unwrap();
        assert_eq!(row.status, "restored");
        assert!(row.restored_at.is_some());
        assert!(f.exists());
        assert_eq!(fs::read(&f).unwrap(), vec![b'R'; 77]);
        let st: String = conn
            .query_row(
                "SELECT status FROM cleanup_candidates WHERE file_entry_id='f1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(st, "pending");
        // 重复恢复 → 拒绝。
        assert!(matches!(
            restore(&mut conn, &qid),
            Err(CleanError::Rejected(_))
        ));
        let _ = ex;

        // 再隔离一次，然后 purge。
        let c2 = add_candidate(
            &conn,
            "t1",
            2,
            &f.to_string_lossy(),
            77,
            "application_cache",
            "low",
        );
        execute(&mut conn, "t1", &[c2], &root.join("quarantine"), true).unwrap();
        let q2 = list_quarantine(&conn, Some("quarantined"), 10).unwrap();
        assert_eq!(q2.len(), 1);
        let row = purge(&mut conn, &q2[0].id).unwrap();
        assert_eq!(row.status, "purged");
        assert!(!f.exists());
        assert!(!Path::new(row.quarantine_path.as_ref().unwrap()).exists());
        assert!(matches!(
            purge(&mut conn, &q2[0].id),
            Err(CleanError::Rejected(_))
        ));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restore_rejects_hash_mismatch() {
        let (root, mut conn) = fixture("hashguard");
        new_task(&conn, "t1");
        let f = root.join("tree/.cache/h.bin");
        fs::write(&f, vec![b'H'; 40]).unwrap();
        let c = add_candidate(
            &conn,
            "t1",
            1,
            &f.to_string_lossy(),
            40,
            "application_cache",
            "low",
        );
        execute(&mut conn, "t1", &[c], &root.join("quarantine"), true).unwrap();
        let q = list_quarantine(&conn, Some("quarantined"), 10).unwrap();
        // 隔离区文件内容被外部篡改。
        fs::write(q[0].quarantine_path.as_ref().unwrap(), b"tampered!").unwrap();
        let err = restore(&mut conn, &q[0].id).unwrap_err();
        assert!(err.to_string().contains("哈希校验"), "实得 {err}");
        fs::remove_dir_all(&root).unwrap();
    }

    // ============ Sprint 6：系统回收站模式 ============

    /// fake mover：直接删文件并记录（单测不碰真实回收站）。
    struct FakeTrash {
        moved: std::cell::RefCell<Vec<String>>,
        fail: bool,
    }

    impl quarantine::TrashMover for FakeTrash {
        fn move_to_trash(&self, path: &Path) -> Result<(), String> {
            if self.fail {
                return Err("模拟回收站不可用".into());
            }
            let _ = fs::remove_file(path);
            self.moved
                .borrow_mut()
                .push(path.to_string_lossy().into_owned());
            Ok(())
        }
    }

    #[test]
    fn native_trash_records_trashed_state() {
        let (root, mut conn) = fixture("native");
        new_task(&conn, "t1");
        let f = root.join("tree/docs/gone.bin");
        fs::write(&f, b"bye").unwrap();
        let c1 = add_candidate(&conn, "t1", 1, &f.to_string_lossy(), 3, "large_file", "low");

        let ex = execute_with(
            &mut conn,
            "t1",
            &[c1.clone()],
            &root.join("quarantine"),
            CleanupMode::NativeTrash,
            &FakeTrash {
                moved: Default::default(),
                fail: false,
            },
            true,
        )
        .unwrap();
        assert_eq!(ex.operation_type, "native_trash");
        assert_eq!(ex.status, "completed");
        assert!(!f.exists(), "fake mover 应已把源文件搬走");

        // 行状态 = trashed，quarantine_path = NULL，哈希照记；隔离目录未被使用。
        let items = cleanup_store::fetch_quarantine_items(&conn, Some("trashed"), 50).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].quarantine_path, None);
        assert_eq!(items[0].file_hash.as_deref().map(str::len), Some(64));
        assert!(
            !root.join("quarantine").exists(),
            "native_trash 不该在隔离目录留下文件"
        );

        // 操作日志类型 + 候选/计划项状态。
        let ops = cleanup_store::list_operations(&conn, 10).unwrap();
        assert_eq!(ops[0].operation_type, "native_trash");
        let cand_status: String = conn
            .query_row(
                "SELECT status FROM cleanup_candidates WHERE id=?1",
                [&c1],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cand_status, "trashed");
        let item_status: String = conn
            .query_row("SELECT status FROM cleanup_plan_items LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(item_status, "trashed");

        // restore / purge 对 trashed 给专属回收站文案（系统 UI 负责恢复）。
        let tid = items[0].id.clone();
        let err = restore(&mut conn, &tid).unwrap_err().to_string();
        assert!(err.contains("系统回收站"), "实得 {err}");
        let err = purge(&mut conn, &tid).unwrap_err().to_string();
        assert!(err.contains("系统回收站"), "实得 {err}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn native_trash_mover_failure_keeps_file() {
        let (root, mut conn) = fixture("nativefail");
        new_task(&conn, "t1");
        let f = root.join("tree/docs/keep.bin");
        fs::write(&f, b"keep").unwrap();
        let c1 = add_candidate(&conn, "t1", 1, &f.to_string_lossy(), 4, "large_file", "low");

        let ex = execute_with(
            &mut conn,
            "t1",
            &[c1],
            &root.join("quarantine"),
            CleanupMode::NativeTrash,
            &FakeTrash {
                moved: Default::default(),
                fail: true,
            },
            true,
        )
        .unwrap();
        assert_eq!(ex.status, "failed");
        assert_eq!(ex.failed_count, 1);
        assert!(f.exists(), "搬运失败 → 文件必须留在原位置");
        // 候选回 pending（既有失败语义复用）。
        let status: String = conn
            .query_row(
                "SELECT status FROM cleanup_candidates WHERE id='c1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "pending");
        fs::remove_dir_all(&root).unwrap();
    }

    /// Sprint 7 多文件系统语义：modified_at 未入库（exFAT 等）→ 只校验
    /// 大小；mtime/内容小变动不再误拦（哈希按执行时刻重算并存档）。
    #[test]
    fn identity_skips_mtime_when_not_recorded() {
        let (root, mut conn) = fixture("mtimeskip");
        new_task(&conn, "t1");
        let f = root.join("tree/docs/e.bin");
        fs::write(&f, b"same").unwrap();
        let c1 = add_candidate(&conn, "t1", 1, &f.to_string_lossy(), 4, "large_file", "low");
        conn.execute("UPDATE file_entries SET modified_at = NULL", [])
            .unwrap();
        // 等长改写：mtime 与内容都变了，但只有 size 参与校验。
        fs::write(&f, b"samf").unwrap();

        let ex = execute(&mut conn, "t1", &[c1], &root.join("quarantine"), true).unwrap();
        assert_eq!(ex.status, "completed", "实得 {ex:?}");
        fs::remove_dir_all(&root).unwrap();
    }

    // ============ Sprint 7：一致性检查 ============

    #[test]
    fn consistency_clean_after_quarantine() {
        let (root, mut conn) = fixture("consist-ok");
        new_task(&conn, "t1");
        let f = root.join("tree/docs/c.bin");
        fs::write(&f, b"cc").unwrap();
        let c1 = add_candidate(&conn, "t1", 1, &f.to_string_lossy(), 2, "large_file", "low");
        execute(&mut conn, "t1", &[c1], &root.join("quarantine"), true).unwrap();

        let r = consistency_check(&conn, &root.join("quarantine")).unwrap();
        assert!(r.is_clean(), "正常执行后应无差异: {r:?}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn consistency_detects_orphans_missing_and_stale() {
        let (root, mut conn) = fixture("consist-bad");
        new_task(&conn, "t1");
        let f = root.join("tree/docs/m.bin");
        fs::write(&f, b"mm").unwrap();
        let c1 = add_candidate(&conn, "t1", 1, &f.to_string_lossy(), 2, "large_file", "low");
        execute(&mut conn, "t1", &[c1], &root.join("quarantine"), true).unwrap();

        // ① 孤儿：目录里塞一个没有任何行引用的文件。
        fs::write(root.join("quarantine/zz-orphan__x.bin"), b"x").unwrap();
        // ② 丢失：把已入库 quarantined 的物理文件删掉。
        let q = list_quarantine(&conn, Some("quarantined"), 10).unwrap();
        fs::remove_file(q[0].quarantine_path.as_ref().unwrap()).unwrap();
        // ③ running 残留：手工插一条未 finish 的操作。
        insert_raw_running(&conn, "op-stale");

        let r = consistency_check(&conn, &root.join("quarantine")).unwrap();
        assert!(!r.is_clean());
        assert_eq!(r.orphan_files.len(), 1, "实得 {:?}", r.orphan_files);
        assert!(r.orphan_files[0].ends_with("zz-orphan__x.bin"));
        assert_eq!(r.missing_files.len(), 1, "实得 {:?}", r.missing_files);
        assert!(r.missing_files[0].contains("m.bin"));
        assert_eq!(r.stale_operations, vec!["op-stale".to_string()]);
        fs::remove_dir_all(&root).unwrap();
    }

    /// 直接插一条 status=running 的操作（模拟 execute 中途崩溃）。
    fn insert_raw_running(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO cleanup_plans (id, scan_task_id, status, estimated_bytes, created_at)
             VALUES (?1, 't1', 'confirmed', 0, 1)",
            rusqlite::params![format!("plan-{id}")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cleanup_operations
                (id, plan_id, status, operation_type, requested_bytes, started_at)
             VALUES (?1, ?2, 'running', 'quarantine', 0, 1)",
            rusqlite::params![id, format!("plan-{id}")],
        )
        .unwrap();
    }

    #[test]
    fn cleanup_mode_parse() {
        assert_eq!(CleanupMode::parse(""), Some(CleanupMode::Quarantine));
        assert_eq!(CleanupMode::parse("QUARANTINE"), Some(CleanupMode::Quarantine));
        assert_eq!(CleanupMode::parse("native_trash"), Some(CleanupMode::NativeTrash));
        assert_eq!(CleanupMode::parse("trash"), Some(CleanupMode::NativeTrash));
        assert_eq!(CleanupMode::parse("delete_permanently"), None);
        assert_eq!(CleanupMode::NativeTrash.as_str(), "native_trash");
    }
}

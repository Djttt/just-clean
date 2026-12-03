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

// ============ 安全清理（Sprint 3） ============

/// 清理计划预览条目：`include = false` 时 `reject_reason` 说明原因。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCleanupPreviewItem {
    pub candidate_id: String,
    pub path: String,
    pub name: String,
    pub risk_level: String,
    pub estimated_bytes: i64,
    pub include: bool,
    pub reject_reason: Option<String>,
}

/// 清理计划预览（UI 确认弹窗的数据源）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCleanupPreview {
    pub items: Vec<ApiCleanupPreviewItem>,
    pub included_count: i64,
    pub rejected_count: i64,
    pub estimated_bytes: i64,
}

/// 单项执行失败。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCleanupFailure {
    pub candidate_id: String,
    pub path: String,
    pub error: String,
}

/// 一次清理执行的结果。`status`: completed | partial | failed。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCleanupExecution {
    pub plan_id: String,
    pub operation_id: String,
    /// quarantine | native_trash（Sprint 6）
    pub operation_type: String,
    pub status: String,
    pub quarantined_count: i64,
    pub failed_count: i64,
    pub actual_bytes: i64,
    pub failures: Vec<ApiCleanupFailure>,
}

/// 隔离区条目。`status`: quarantined | restored | purged | trashed。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiQuarantineItem {
    pub id: String,
    pub operation_id: String,
    pub original_path: String,
    pub quarantine_path: Option<String>,
    pub file_size: i64,
    pub file_hash: Option<String>,
    pub status: String,
    pub quarantined_at: i64,
    pub restored_at: Option<i64>,
}

/// 操作日志行。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiCleanupOperation {
    pub id: String,
    pub plan_id: String,
    pub status: String,
    pub operation_type: String,
    pub requested_bytes: i64,
    pub actual_bytes: i64,
    pub error_message: Option<String>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
}

fn to_preview_item(i: cleaner::PlanPreviewItem) -> ApiCleanupPreviewItem {
    ApiCleanupPreviewItem {
        candidate_id: i.candidate_id,
        path: i.path,
        name: i.name,
        risk_level: i.risk_level,
        estimated_bytes: i.estimated_bytes,
        include: i.include,
        reject_reason: i.reject_reason,
    }
}

fn to_quarantine_item(r: database::cleanup_store::QuarantineRow) -> ApiQuarantineItem {
    ApiQuarantineItem {
        id: r.id,
        operation_id: r.operation_id,
        original_path: r.original_path,
        quarantine_path: r.quarantine_path,
        file_size: r.file_size,
        file_hash: r.file_hash,
        status: r.status,
        quarantined_at: r.quarantined_at,
        restored_at: r.restored_at,
    }
}

/// 生成清理计划预览（只读）；UI 据此弹「确认清理」对话框。
pub async fn preview_cleanup(
    db_path: String,
    task_id: String,
    candidate_ids: Vec<String>,
) -> Result<ApiCleanupPreview, String> {
    let conn = open_conn(&db_path)?;
    let pv = cleaner::preview(&conn, &task_id, &candidate_ids).map_err(|e| e.to_string())?;
    Ok(ApiCleanupPreview {
        included_count: pv.included_count as i64,
        rejected_count: pv.rejected_count as i64,
        estimated_bytes: pv.estimated_bytes,
        items: pv.items.into_iter().map(to_preview_item).collect(),
    })
}

/// 执行清理（移入隔离区）。`confirm` 必须来自用户确认弹窗；
/// `quarantine_dir` = 隔离区根目录（默认放数据库旁，见 Dart 端）。
pub async fn execute_cleanup(
    db_path: String,
    task_id: String,
    candidate_ids: Vec<String>,
    quarantine_dir: String,
    confirm: bool,
    mode: String,
) -> Result<ApiCleanupExecution, String> {
    let mode = cleaner::CleanupMode::parse(&mode)
        .ok_or_else(|| format!("未知清理方式: {mode}"))?;
    let mut conn = open_conn(&db_path)?;
    let ex = cleaner::execute_with_mode(
        &mut conn,
        &task_id,
        &candidate_ids,
        std::path::Path::new(&quarantine_dir),
        mode,
        confirm,
    )
    .map_err(|e| e.to_string())?;
    Ok(ApiCleanupExecution {
        plan_id: ex.plan_id,
        operation_id: ex.operation_id,
        operation_type: ex.operation_type,
        status: ex.status,
        quarantined_count: ex.quarantined_count as i64,
        failed_count: ex.failed_count as i64,
        actual_bytes: ex.actual_bytes,
        failures: ex
            .failures
            .into_iter()
            .map(|f| ApiCleanupFailure {
                candidate_id: f.candidate_id,
                path: f.path,
                error: f.error,
            })
            .collect(),
    })
}

/// 隔离区列表（`status` 过滤，如 "quarantined"；空 = 全部）。
pub async fn list_quarantine(
    db_path: String,
    status: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<ApiQuarantineItem>, String> {
    let conn = open_conn(&db_path)?;
    let rows = cleaner::list_quarantine(&conn, status.as_deref(), limit.unwrap_or(100))
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(to_quarantine_item).collect())
}

/// 从隔离区恢复文件（哈希校验 + 不覆盖原位置文件）。
pub async fn restore_quarantine(
    db_path: String,
    item_id: String,
) -> Result<ApiQuarantineItem, String> {
    let mut conn = open_conn(&db_path)?;
    let row = cleaner::restore(&mut conn, &item_id).map_err(|e| e.to_string())?;
    Ok(to_quarantine_item(row))
}

/// 彻底删除隔离文件（用户明确操作）。
pub async fn purge_quarantine(
    db_path: String,
    item_id: String,
) -> Result<ApiQuarantineItem, String> {
    let mut conn = open_conn(&db_path)?;
    let row = cleaner::purge(&mut conn, &item_id).map_err(|e| e.to_string())?;
    Ok(to_quarantine_item(row))
}

/// 操作日志（最近优先）。
pub async fn list_cleanup_operations(
    db_path: String,
    limit: Option<i64>,
) -> Result<Vec<ApiCleanupOperation>, String> {
    let conn = open_conn(&db_path)?;
    let rows = cleaner::list_operations(&conn, limit.unwrap_or(50)).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|r| ApiCleanupOperation {
            id: r.id,
            plan_id: r.plan_id,
            status: r.status,
            operation_type: r.operation_type,
            requested_bytes: r.requested_bytes,
            actual_bytes: r.actual_bytes,
            error_message: r.error_message,
            started_at: r.started_at,
            completed_at: r.completed_at,
        })
        .collect())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ============ 设置与会话（Sprint 4） ============

/// app_settings 一行。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiSetting {
    pub key: String,
    pub value: String,
}

/// 最近完成扫描的摘要（冷启动恢复「上次扫描」会话）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiTaskSummary {
    pub task_id: String,
    pub status: String,
    pub files_scanned: i64,
    pub bytes_scanned: i64,
    pub errors_count: i64,
    pub completed_at: Option<i64>,
}

/// 全部设置（按 key 排序）。
pub async fn get_settings(db_path: String) -> Result<Vec<ApiSetting>, String> {
    let conn = open_conn(&db_path)?;
    let rows = database::settings_store::all_settings(&conn).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|r| ApiSetting {
            key: r.key,
            value: r.value,
        })
        .collect())
}

/// 写入设置（UPSERT）；设置页「改动即存」。
pub async fn set_setting(db_path: String, key: String, value: String) -> Result<(), String> {
    let conn = open_conn(&db_path)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    database::settings_store::set_setting(&conn, &key, &value, now).map_err(|e| e.to_string())
}

/// 最近一次 completed 扫描；从未扫描过返回 `None`。
pub async fn get_latest_scan_task(db_path: String) -> Result<Option<ApiTaskSummary>, String> {
    let conn = open_conn(&db_path)?;
    let row = database::scan_store::latest_completed_task(&conn).map_err(|e| e.to_string())?;
    Ok(row.map(|r| ApiTaskSummary {
        task_id: r.id,
        status: r.status,
        files_scanned: r.files_scanned,
        bytes_scanned: r.bytes_scanned,
        errors_count: r.errors_count,
        completed_at: r.completed_at,
    }))
}

// ============ AI 系统（Sprint 5） ============

/// 一条 AI 分析结果（对应 ai_analyses 行）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiAiAnalysis {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    /// local_heuristic | anthropic | openai
    pub provider: String,
    pub model_name: Option<String>,
    pub category: Option<String>,
    pub risk_level: Option<String>,
    pub recommendation: Option<String>,
    pub explanation: Option<String>,
    pub confidence: Option<f64>,
    pub created_at: i64,
}

fn into_api_analysis(a: ai_runtime::AiAnalysis) -> ApiAiAnalysis {
    ApiAiAnalysis {
        id: a.id,
        target_type: a.target_type,
        target_id: a.target_id,
        provider: a.provider,
        model_name: a.model_name,
        category: a.category,
        risk_level: a.risk_level,
        recommendation: a.recommendation,
        explanation: a.explanation,
        confidence: a.confidence,
        created_at: a.created_at,
    }
}

fn into_api_row(r: database::ai_store::AiAnalysisRow) -> ApiAiAnalysis {
    ApiAiAnalysis {
        id: r.id,
        target_type: r.target_type,
        target_id: r.target_id,
        provider: r.provider,
        model_name: r.model_name,
        category: r.category,
        risk_level: r.risk_level,
        recommendation: r.recommendation,
        explanation: r.explanation,
        confidence: r.confidence,
        created_at: r.created_at,
    }
}

/// Agent 对话回复。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiAgentReply {
    pub text: String,
    pub plan_id: Option<String>,
}

/// 本地模型状态。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiModelStatus {
    pub name: String,
    pub version: String,
    pub downloaded: bool,
    pub path: Option<String>,
    pub size_bytes: Option<i64>,
}

fn model_status_api() -> ApiModelStatus {
    let base = ai_runtime::ModelManager::default_base_dir();
    let m = ai_runtime::DEFAULT_MODEL;
    let (downloaded, path, size) = match ai_runtime::ModelManager::status(&base, &m) {
        ai_runtime::ModelStatus::Ready { path, size_bytes } => {
            (true, Some(path), Some(size_bytes))
        }
        ai_runtime::ModelStatus::Corrupt { path } => (false, Some(path), None),
        ai_runtime::ModelStatus::NotDownloaded => (false, None, None),
    };
    ApiModelStatus {
        name: m.name.to_string(),
        version: m.version.to_string(),
        downloaded,
        path,
        size_bytes: size,
    }
}

/// 分析单个文件：离线走启发式；云端启用时联网分析、失败自动降级。
pub async fn ai_analyze_file(db_path: String, file_id: String) -> Result<ApiAiAnalysis, String> {
    let conn = open_conn(&db_path)?;
    let reply = tokio::task::spawn_blocking(move || {
        let settings = ai_runtime::load_provider_settings(&conn);
        let transport = ai_runtime::UreqTransport;
        ai_runtime::analyze_file(&conn, &file_id, &settings, Some(&transport), now_ms())
            .map(|a| into_api_analysis(a))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(reply)
}

/// 磁盘摘要（针对整个扫描任务）。
pub async fn ai_disk_summary(db_path: String, task_id: String) -> Result<ApiAiAnalysis, String> {
    let conn = open_conn(&db_path)?;
    tokio::task::spawn_blocking(move || {
        let settings = ai_runtime::load_provider_settings(&conn);
        let transport = ai_runtime::UreqTransport;
        ai_runtime::disk_summary(&conn, &task_id, &settings, Some(&transport), now_ms())
            .map(into_api_analysis)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Agent 自然语言对话（只读工具 + create_cleanup_plan）。
pub async fn agent_chat(
    db_path: String,
    task_id: String,
    question: String,
) -> Result<ApiAgentReply, String> {
    let conn = open_conn(&db_path)?;
    tokio::task::spawn_blocking(move || {
        let settings = ai_runtime::load_provider_settings(&conn);
        let transport = ai_runtime::UreqTransport;
        ai_runtime::chat(&conn, &task_id, &question, &settings, Some(&transport), now_ms())
            .map(|r| ApiAgentReply {
                text: r.text,
                plan_id: r.plan_id,
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 最近的分析记录（最近优先）。
pub async fn ai_list_analyses(
    db_path: String,
    limit: Option<i64>,
) -> Result<Vec<ApiAiAnalysis>, String> {
    let conn = open_conn(&db_path)?;
    let rows =
        database::ai_store::recent_analyses(&conn, limit.unwrap_or(20)).map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(into_api_row).collect())
}

/// 设置页「测试连接」（一次最小请求；错误信息直接面向用户）。
pub async fn ai_test_cloud(db_path: String) -> Result<String, String> {
    let conn = open_conn(&db_path)?;
    tokio::task::spawn_blocking(move || {
        let settings = ai_runtime::load_provider_settings(&conn);
        let transport = ai_runtime::UreqTransport;
        ai_runtime::test_cloud(&settings, &transport).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 本地模型状态（默认可不下载；基础功能不依赖它）。
pub async fn ai_model_status() -> Result<ApiModelStatus, String> {
    Ok(model_status_api())
}

/// 下载默认本地模型（sha256 校验 + 原子落位）。
pub async fn ai_download_model() -> Result<ApiModelStatus, String> {
    tokio::task::spawn_blocking(|| {
        let base = ai_runtime::ModelManager::default_base_dir();
        let fetcher = ai_runtime::UreqFetcher;
        ai_runtime::ModelManager::ensure(&base, &ai_runtime::DEFAULT_MODEL, &fetcher)
            .map_err(|e| e.to_string())?;
        Ok(model_status_api())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ============ 平台探测（Sprint 6） ============

/// 目录权限实测结果（扫描页授权预检）。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiProbeResult {
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub readable: bool,
    pub writable: bool,
    pub message: String,
}

/// 探测目录可读/可写（可写 = 真实试写探针文件）。
pub async fn probe_directory(path: String) -> Result<ApiProbeResult, String> {
    let r = platform_common::probe_directory(&path);
    Ok(ApiProbeResult {
        path: r.path,
        exists: r.exists,
        is_dir: r.is_dir,
        readable: r.readable,
        writable: r.writable,
        message: r.message,
    })
}

// ============ 一致性与更新（Sprint 7） ============

/// 隔离区一致性对账结果。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiConsistencyReport {
    pub ok: bool,
    /// 隔离目录中无数据库引用的孤儿文件路径。
    pub orphan_files: Vec<String>,
    /// 状态为隔离中但物理文件丢失的记录。
    pub missing_files: Vec<String>,
    /// 崩溃残留的 running 操作 id。
    pub stale_operations: Vec<String>,
}

/// 对账隔离区目录 ↔ 数据库 ↔ 操作日志（只读报告，不自动处置）。
pub async fn consistency_check(
    db_path: String,
    quarantine_dir: String,
) -> Result<ApiConsistencyReport, String> {
    let conn = open_conn(&db_path)?;
    let r = cleaner::consistency_check(&conn, std::path::Path::new(&quarantine_dir))
        .map_err(|e| e.to_string())?;
    Ok(ApiConsistencyReport {
        ok: r.is_clean(),
        orphan_files: r.orphan_files,
        missing_files: r.missing_files,
        stale_operations: r.stale_operations,
    })
}

/// 更新检查结果。
#[frb]
#[derive(Debug, Clone)]
pub struct ApiUpdateInfo {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
    pub notes: String,
    pub url: String,
}

/// 检查更新（feed 为空用默认源；网络失败返回错误消息，不影响核心功能）。
pub async fn check_update(
    feed_url: String,
    current_version: String,
) -> Result<ApiUpdateInfo, String> {
    tokio::task::spawn_blocking(move || {
        let getter = ai_runtime::UreqGetter;
        ai_runtime::check_update(&feed_url, &current_version, &getter)
            .map(|i| ApiUpdateInfo {
                current: i.current,
                latest: i.latest,
                update_available: i.update_available,
                notes: i.notes,
                url: i.url,
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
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
        assert_eq!(first.applied_migrations, vec![1, 2, 3]);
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

    /// Sprint 3 验收链路：扫描 → 分析 → 预览 → 确认执行（隔离）→
    /// 恢复 / 彻底删除 → 操作日志。
    #[tokio::test]
    async fn cleanup_api_end_to_end() {
        use std::time::{Duration, Instant};

        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ffi-clean-{}", std::process::id()));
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
        run_analysis(db.clone(), id.clone(), Some(1), Some(1024))
            .await
            .unwrap();

        let cands = get_cleanup_candidates(db.clone(), id.clone(), None, None)
            .await
            .unwrap();
        assert_eq!(cands.len(), 3);
        let ids: Vec<String> = cands.iter().map(|c| c.id.clone()).collect();

        // 预览：全部可清理，估算 = 200 + 200 + 1500。
        let pv = preview_cleanup(db.clone(), id.clone(), ids.clone())
            .await
            .unwrap();
        assert_eq!(pv.included_count, 3);
        assert_eq!(pv.rejected_count, 0);
        assert_eq!(pv.estimated_bytes, 1900);
        assert!(pv.items.iter().all(|i| i.include));

        // 未经确认 → 拒绝执行。
        let err = execute_cleanup(
            db.clone(),
            id.clone(),
            ids.clone(),
            dir.join("quarantine").to_string_lossy().into_owned(),
            false,
            "quarantine".into(),
        )
        .await
        .unwrap_err();
        assert!(err.contains("确认"), "实得 {err}");

        let ex = execute_cleanup(
            db.clone(),
            id.clone(),
            ids.clone(),
            dir.join("quarantine").to_string_lossy().into_owned(),
            true,
            "quarantine".into(),
        )
        .await
        .unwrap();
        assert_eq!(ex.status, "completed");
        assert_eq!(ex.quarantined_count, 3);
        assert_eq!(ex.actual_bytes, 1900);
        assert!(!tree.join("video.mp4").exists());
        assert!(!tree.join("app/.cache/blob.bin").exists());
        assert!(tree.join("docs/one.bin").exists(), "重复组保留的那份不动");

        let q = list_quarantine(db.clone(), Some("quarantined".into()), None)
            .await
            .unwrap();
        assert_eq!(q.len(), 3);
        assert!(q
            .iter()
            .all(|i| i.file_hash.as_deref().map(str::len) == Some(64)));

        // 原位置被占 → 拒绝恢复，隔离文件不动。
        let video = q
            .iter()
            .find(|i| i.original_path.ends_with("video.mp4"))
            .unwrap();
        std::fs::write(tree.join("video.mp4"), b"occupant").unwrap();
        let err = restore_quarantine(db.clone(), video.id.clone())
            .await
            .unwrap_err();
        assert!(err.contains("原位置"), "实得 {err}");
        std::fs::remove_file(tree.join("video.mp4")).unwrap();

        let back = restore_quarantine(db.clone(), video.id.clone())
            .await
            .unwrap();
        assert_eq!(back.status, "restored");
        assert_eq!(
            std::fs::read(tree.join("video.mp4")).unwrap(),
            vec![b'V'; 1500]
        );
        // 重复恢复被拒。
        assert!(restore_quarantine(db.clone(), video.id.clone())
            .await
            .is_err());

        // 彻底删除缓存那份。
        let blob = q
            .iter()
            .find(|i| i.original_path.ends_with("blob.bin"))
            .unwrap();
        let purged = purge_quarantine(db.clone(), blob.id.clone()).await.unwrap();
        assert_eq!(purged.status, "purged");
        assert!(!std::path::Path::new(purged.quarantine_path.as_ref().unwrap()).exists());

        // 操作日志：一次完整执行。
        let ops = list_cleanup_operations(db.clone(), None).await.unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].status, "completed");
        assert_eq!(ops[0].operation_type, "quarantine");
        assert_eq!(ops[0].actual_bytes, 1900);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sprint 4 会话/设置链路：空库无任务 → 扫描完成可恢复 + 设置 UPSERT。
    #[tokio::test]
    async fn settings_and_latest_task_api() {
        use std::time::{Duration, Instant};

        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ffi-s4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tree = dir.join("tree");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(tree.join("a.txt"), vec![b'x'; 40]).unwrap();
        std::fs::write(tree.join("b.bin"), vec![b'y'; 60]).unwrap();
        let db = dir.join("spacepilot.db").to_string_lossy().into_owned();

        assert!(get_latest_scan_task(db.clone()).await.unwrap().is_none());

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

        let latest = get_latest_scan_task(db.clone())
            .await
            .unwrap()
            .expect("completed task");
        assert_eq!(latest.task_id, id);
        assert_eq!(latest.status, "completed");
        assert_eq!(latest.files_scanned, 2);
        assert_eq!(latest.bytes_scanned, 100);

        set_setting(db.clone(), "scan.default_root".into(), "/home/test".into())
            .await
            .unwrap();
        set_setting(db.clone(), "ui.theme".into(), "dark".into())
            .await
            .unwrap();
        set_setting(db.clone(), "ui.theme".into(), "light".into())
            .await
            .unwrap(); // UPSERT 不重复。
        let all = get_settings(db.clone()).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].key, "scan.default_root");
        assert_eq!(all[1].key, "ui.theme");
        assert_eq!(all[1].value, "light");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sprint 5 验收链路（断网/无 key）：分析走本地启发式并落库；
    /// Agent 对话返回「未启用」提示；模型状态可查。
    #[tokio::test]
    async fn ai_api_offline_end_to_end() {
        use std::time::{Duration, Instant};

        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ffi-ai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tree = dir.join("tree");
        std::fs::create_dir_all(tree.join("app/.cache")).unwrap();
        std::fs::write(tree.join("app/.cache/blob.bin"), vec![b'B'; 200]).unwrap();
        std::fs::write(tree.join("notes.md"), b"# hi").unwrap();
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

        let files = get_large_files(db.clone(), id.clone(), None, Some(10), None)
            .await
            .unwrap();
        let blob = files.iter().find(|f| f.name == "blob.bin").unwrap();

        // 无 key（默认设置）→ 本地启发式，provider 明确标注。
        let a = ai_analyze_file(db.clone(), blob.id.clone()).await.unwrap();
        assert_eq!(a.provider, "local_heuristic");
        assert_eq!(a.target_type, "file");
        assert_eq!(a.target_id, blob.id);
        assert!(a.explanation.as_deref().unwrap().contains("本地"));

        let summary = ai_disk_summary(db.clone(), id.clone()).await.unwrap();
        assert_eq!(summary.provider, "local_heuristic");
        // file_entries 含目录行：root tree + app + app/.cache + 2 文件。
        assert!(summary.explanation.as_deref().unwrap().contains("共 5 个文件"));

        let listed = ai_list_analyses(db.clone(), None).await.unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed[0].created_at >= listed[1].created_at);

        let reply = agent_chat(db.clone(), id.clone(), "哪里占空间？".into())
            .await
            .unwrap();
        assert!(reply.text.contains("云端 AI 未启用"), "实得 {}", reply.text);
        assert!(reply.plan_id.is_none());

        let ms = ai_model_status().await.unwrap();
        assert_eq!(ms.name, "file-classifier-mini");

        // 未知文件 → 明确错误。
        assert!(ai_analyze_file(db.clone(), "ghost".into()).await.is_err());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sprint 6 真实系统回收站端到端（Linux=freedesktop；mac/win 见
    /// docs/PLATFORM.md 真机清单）。走真实 `SystemTrash`，非注入。
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn native_trash_api_end_to_end() {
        use std::time::{Duration, Instant};

        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ffi-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tree = dir.join("tree");
        std::fs::create_dir_all(tree.join("app/.cache")).unwrap();
        std::fs::write(tree.join("app/.cache/blob.bin"), vec![b'B'; 128]).unwrap();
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
        run_analysis(db.clone(), id.clone(), Some(1), Some(1 << 30))
            .await
            .unwrap();
        let cands = get_cleanup_candidates(db.clone(), id.clone(), None, None)
            .await
            .unwrap();
        let blob = cands
            .iter()
            .find(|c| c.name == "blob.bin")
            .expect("cache candidate");

        // 未知模式 → 明确错误。
        assert!(execute_cleanup(
            db.clone(),
            id.clone(),
            vec![blob.id.clone()],
            dir.join("quarantine").to_string_lossy().into_owned(),
            true,
            "shred".into(),
        )
        .await
        .unwrap_err()
        .contains("未知清理方式"));

        let ex = execute_cleanup(
            db.clone(),
            id.clone(),
            vec![blob.id.clone()],
            dir.join("quarantine").to_string_lossy().into_owned(),
            true,
            "native_trash".into(),
        )
        .await
        .unwrap();
        assert_eq!(ex.operation_type, "native_trash");
        assert_eq!(ex.status, "completed", "失败明细: {:?}", ex.failures);
        assert!(!tree.join("app/.cache/blob.bin").exists());
        assert!(
            !dir.join("quarantine").join("blob.bin").exists(),
            "不该落在自家隔离区"
        );

        let q = list_quarantine(db.clone(), Some("trashed".into()), None)
            .await
            .unwrap();
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].quarantine_path, None);

        // 恢复归系统 UI 管。
        let err = restore_quarantine(db.clone(), q[0].id.clone())
            .await
            .unwrap_err();
        assert!(err.contains("系统回收站"), "实得 {err}");

        let ops = list_cleanup_operations(db.clone(), None).await.unwrap();
        assert_eq!(ops[0].operation_type, "native_trash");

        // 权限探测端点。
        let probe = probe_directory("/usr".into()).await.unwrap();
        assert!(probe.exists && probe.is_dir && probe.readable);
        let ghost = probe_directory("/jc/ghost/dir".into()).await.unwrap();
        assert!(!ghost.exists && !ghost.readable);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sprint 7：一致性检查端点（隔离→塞孤儿→删物理文件，报告逐项命中）。
    #[tokio::test]
    async fn consistency_check_api() {
        use std::time::{Duration, Instant};

        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ffi-consist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tree = dir.join("tree");
        std::fs::create_dir_all(tree.join("app/.cache")).unwrap();
        std::fs::write(tree.join("app/.cache/blob.bin"), vec![b'B'; 64]).unwrap();
        let db = dir.join("spacepilot.db").to_string_lossy().into_owned();
        let qdir = dir.join("quarantine");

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
        run_analysis(db.clone(), id.clone(), Some(1), Some(1 << 30))
            .await
            .unwrap();
        let cands = get_cleanup_candidates(db.clone(), id.clone(), None, None)
            .await
            .unwrap();
        let ids: Vec<String> = cands.iter().map(|c| c.id.clone()).collect();
        execute_cleanup(
            db.clone(),
            id.clone(),
            ids,
            qdir.to_string_lossy().into_owned(),
            true,
            "quarantine".into(),
        )
        .await
        .unwrap();

        let r = consistency_check(db.clone(), qdir.to_string_lossy().into_owned())
            .await
            .unwrap();
        assert!(r.ok, "正常执行后应干净: {r:?}");

        // 孤儿文件。
        std::fs::create_dir_all(&qdir).unwrap();
        std::fs::write(qdir.join("stray__x.bin"), b"x").unwrap();
        let r2 = consistency_check(db.clone(), qdir.to_string_lossy().into_owned())
            .await
            .unwrap();
        assert!(!r2.ok);
        assert_eq!(r2.orphan_files.len(), 1);

        // 隔离中的物理文件被外部删除 → missing。
        let q = list_quarantine(db.clone(), Some("quarantined".into()), None)
            .await
            .unwrap();
        std::fs::remove_file(q[0].quarantine_path.as_ref().unwrap()).unwrap();
        let r3 = consistency_check(db.clone(), qdir.to_string_lossy().into_owned())
            .await
            .unwrap();
        assert_eq!(r3.missing_files.len(), 1);
        assert!(r3.stale_operations.is_empty());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}

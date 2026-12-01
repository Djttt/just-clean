//! 扫描请求 / 结果数据类型。

use std::path::PathBuf;

/// 调用方给扫描引擎的输入。
#[derive(Debug, Clone)]
pub struct ScanRequest {
    /// 用户授权扫描的根目录。不存在/不可读的根目录记为错误，不中断整体扫描。
    pub roots: Vec<PathBuf>,
    /// 每个根目录下的最大深度（根目录自身为 depth 0）。`None` = 不限制。
    pub max_depth: Option<usize>,
    /// false 时，点开头的条目（根目录自身除外）不入库、不计数。
    pub include_hidden: bool,
}

impl Default for ScanRequest {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            max_depth: None,
            include_hidden: true,
        }
    }
}

/// 一个被访问到的文件系统对象，一行 `file_entries` 的原料。
///
/// 时间戳统一为 Unix 毫秒；`file_id`/`device_id` 仅在支持的平台（unix）可用。
#[derive(Debug, Clone)]
pub struct ScannedEntry {
    pub path: String,
    pub name: String,
    pub extension: Option<String>,
    pub mime_type: Option<String>,
    /// 分类结果（classifier::FileKind 的字符串形式，对应 file_entries.file_type）。
    pub file_type: String,
    pub size_bytes: u64,
    pub created_at: Option<i64>,
    pub modified_at: Option<i64>,
    pub accessed_at: Option<i64>,
    pub device_id: Option<String>,
    pub file_id: Option<String>,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub is_hidden: bool,
}

/// 实时计数器，周期性发给 UI（避免每文件一次 FFI，Claude.md §3.3）。
#[derive(Debug, Clone, Default)]
pub struct ScanProgress {
    pub files_scanned: u64,
    pub dirs_scanned: u64,
    pub bytes_scanned: u64,
    pub errors_count: u64,
    /// 当前正在访问的路径，便于 UI 展示“扫描到哪里了”。
    pub current_path: Option<String>,
}

/// 扫描结束方式。权限错误不会导致失败，只计入 `errors_count`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanFinish {
    Completed,
    Cancelled,
}

/// `scan()` 的最终统计。
#[derive(Debug, Clone)]
pub struct ScanOutcome {
    pub finish: ScanFinish,
    pub files_scanned: u64,
    pub dirs_scanned: u64,
    pub bytes_scanned: u64,
    pub errors_count: u64,
    /// 最多 [`crate::engine::ERROR_SAMPLES`] 条出错路径，供 UI 诊断。
    pub error_samples: Vec<String>,
}

impl Default for ScanOutcome {
    fn default() -> Self {
        Self {
            finish: ScanFinish::Completed,
            files_scanned: 0,
            dirs_scanned: 0,
            bytes_scanned: 0,
            errors_count: 0,
            error_samples: Vec::new(),
        }
    }
}

/// 引擎 → 消费者的事件（批量、限流；SQLite 侧按批开事务）。
pub enum ScanEvent {
    Entries(Vec<ScannedEntry>),
    Progress(ScanProgress),
}

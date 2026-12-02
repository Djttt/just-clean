//! 领域类型。

use serde::{Deserialize, Serialize};

/// 分析目标的类型（ai_analyses.target_type）。
pub const TARGET_FILE: &str = "file";
pub const TARGET_TASK: &str = "scan_task";
pub const TARGET_DIRECTORY: &str = "directory";

/// 一条 AI 分析结论（写入 ai_analyses 的领域表示）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiAnalysis {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    /// local_heuristic | anthropic | openai（provider 列）。
    pub provider: String,
    pub model_name: Option<String>,
    pub category: Option<String>,
    pub risk_level: Option<String>,
    pub recommendation: Option<String>,
    pub explanation: Option<String>,
    pub confidence: Option<f64>,
    pub created_at: i64,
}

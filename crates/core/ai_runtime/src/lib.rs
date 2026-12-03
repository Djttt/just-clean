//! AI 运行时（Claude.md §4）：隐私过滤 → 本地启发式 L2 → 云端 LLM（Anthropic /
//! OpenAI 兼容双协议）→ 结构化输出校验 → Agent 只读工具 → 模型下载管理。
//!
//! 铁律（§3「AI 没有删除文件的权限」）：本 crate 只做分析与计划建议，
//! 绝不直接删除文件；执行仍走 cleaner::execute + 用户确认。
//!
//! ONNX Runtime 推理在 `onnx` feature 之后（默认关）——本地小模型是可选
//! 下载组件，基础扫描/清理/分析在断网、无模型时也必须完好。

pub mod agent;
pub mod cloud;
pub mod heuristic;
pub mod model_manager;
pub mod privacy;
pub mod prompts;
pub mod schema;
pub mod service;
pub mod types;
pub mod update;

#[cfg(feature = "onnx")]
pub mod onnx;

pub use cloud::{CloudClient, LlmTransport, ProviderKind, ProviderSettings, UreqTransport};
pub use model_manager::{
    Fetcher, ModelManager, ModelManifest, ModelStatus, UreqFetcher, DEFAULT_MODEL,
};
pub use service::{
    analyze_file, chat, disk_summary, load_provider_settings, test_cloud, AgentReply, AiError,
};
pub use types::AiAnalysis;
pub use update::{check_update, Getter, UpdateInfo, UreqGetter, DEFAULT_FEED_URL};

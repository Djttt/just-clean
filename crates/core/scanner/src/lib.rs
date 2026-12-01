//! 磁盘扫描引擎（Sprint 1，Claude.md §3.4）。
//!
//! 生产者侧：WalkDir 递归遍历（不跟随符号链接，天然免疫目录环），
//! 提取元数据 → Classifier 按扩展名识别类型 → 以「批量事件」推给消费者：
//! [`ScanEvent::Entries`]（一批文件记录，供 SQLite 批量事务写入）和
//! [`ScanEvent::Progress`]（每 512 条一个进度快照，UI 以 100–300ms 轮询）。
//!
//! 控制侧：[`ScanControl`] 提供取消（原子标志）与暂停/继续（Mutex+Condvar），
//! 遍历循环每处理一个条目就检查一次。
//!
//! 扫描只读取元数据，不读文件内容（内容读取留给哈希/分析阶段）。

pub mod classifier;
pub mod control;
pub mod engine;
pub mod types;

pub use classifier::{classify, FileKind};
pub use control::ScanControl;
pub use engine::{scan, ENTRY_BATCH};
pub use types::{ScanEvent, ScanFinish, ScanOutcome, ScanProgress, ScanRequest, ScannedEntry};

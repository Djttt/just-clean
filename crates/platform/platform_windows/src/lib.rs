//! Windows 原生接口（Win32 / Recycle Bin）。
//!
//! Sprint 6 的系统回收站搬运由 `trash` crate 承担（IFileOperation，
//! 内部 STA 线程）；本 crate 是后续 Windows 专属逻辑的家：长路径
//! （\\?\ 前缀）、卷/回收站 per-drive 语义、Sprint 7 的安装包集成。
//! 语义与验收见 docs/PLATFORM.md。

//! macOS 原生接口（Foundation / Finder Trash）。
//!
//! Sprint 6 的系统回收站搬运由 `trash` crate 承担（Finder API）；
//! 本 crate 是后续 macOS 专属逻辑的家：entitlements/TCC 提示、
//! 卷信息（NSURL resourceValues）、Sprint 7 的签名与公证脚本对接。
//! 语义与验收见 docs/PLATFORM.md。

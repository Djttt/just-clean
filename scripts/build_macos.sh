#!/usr/bin/env bash
# macOS 打包（Claude.md Sprint 6）：先确认 Rust 核心可编译，再 flutter build。
# 前置：Xcode + CocoaPods；Rust/Flutter 在 PATH。签名与公证在 Sprint 7。
# 用法：./scripts/build_macos.sh
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

echo "==> 1/2 Rust 核心（release）"
cargo build --release -p ffi

echo "==> 2/2 Flutter macOS 应用"
(cd apps/desktop && flutter build macos --release)

echo "产物：apps/desktop/build/macos/Build/Products/Release/SpacePilot AI.app"
echo "提示：首跑请验证 Runner 会自动编译 crates/ffi（见 docs/PLATFORM.md）。"

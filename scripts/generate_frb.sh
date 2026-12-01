#!/usr/bin/env bash
# 可重复的 flutter_rust_bridge 代码生成流程 (Claude.md §6.3)。
# 修改 crates/ffi/src/api 后运行本脚本，重新生成 Dart/Rust 桥接代码。
#
# 依赖：cargo install flutter_rust_bridge_codegen --version 2.13.0
#       flutter 在 PATH 上（或设置 FLUTTER_BIN）。
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

if ! command -v flutter_rust_bridge_codegen >/dev/null; then
  echo "flutter_rust_bridge_codegen not found. Run:"
  echo "  cargo install flutter_rust_bridge_codegen --version 2.13.0"
  exit 1
fi

flutter_rust_bridge_codegen generate \
  -r "crate::api" \
  -d "apps/desktop/lib/src/rust" \
  --rust-root "crates/ffi"

echo "OK: regenerated apps/desktop/lib/src/rust/ and crates/ffi/src/frb_generated.rs"

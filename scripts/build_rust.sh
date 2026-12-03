#!/usr/bin/env bash
# 构建 Rust 核心 cdylib（release）。供本地调试与 flutter build 前置检查。
# 用法：./scripts/build_rust.sh
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

cargo build --release -p ffi

echo "产物："
ls -1 target/release/ | grep -E '^librust_lib_spacepilot_desktop\.(so|dylib)$|rust_lib_spacepilot_desktop\.dll$' \
  || ls -1 target/release/*rust_lib_spacepilot* | head -5

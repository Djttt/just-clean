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

APP="apps/desktop/build/macos/Build/Products/Release/SpacePilot AI.app"

# 可选签名 + 公证（Sprint 7；需要 Apple Developer ID，本地不设就跳过）。
#   SIGN_IDENTITY="Developer ID Application: … (TEAMID)"
#   NOTARY_PROFILE="spacepilot"   # 先跑 xcrun notarytool store-credentials spacepilot
if [[ -n "${SIGN_IDENTITY:-}" ]]; then
  echo "==> codesign（$SIGN_IDENTITY）"
  codesign --deep --force --options runtime \
    --entitlements apps/desktop/macos/Runner/Release.entitlements \
    --sign "$SIGN_IDENTITY" "$APP"
  if [[ -n "${NOTARY_PROFILE:-}" ]]; then
    echo "==> notarytool（$NOTARY_PROFILE）"
    ZIP="$(dirname "$APP")/SpacePilot-unsigned.zip"
    ditto -c -k --keepParent "$APP" "$ZIP"
    xcrun notarytool submit "$ZIP" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$APP"
    rm -f "$ZIP"
  fi
else
  echo "（未设置 SIGN_IDENTITY：跳过签名/公证，产物仅本机可跑）"
fi

echo "产物：$APP"
echo "提示：首跑请验证 Runner 会自动编译 crates/ffi（见 docs/PLATFORM.md）。"

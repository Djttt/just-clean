# Windows 打包（Claude.md Sprint 6）：Rust 核心 + flutter build windows。
# 前置：Visual Studio Build Tools（含 C++）、Rust/Flutter 在 PATH。安装包（MSIX/Inno）在 Sprint 7。
# 用法：powershell -ExecutionPolicy Bypass -File scripts\build_windows.ps1
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

Write-Host "==> 1/2 Rust 核心（release）"
cargo build --release -p ffi

Write-Host "==> 2/2 Flutter Windows 应用"
Push-Location (Join-Path $RepoRoot "apps\desktop")
flutter build windows --release
Pop-Location

Write-Host "产物：apps\desktop\build\windows\x64\runner\Release\"

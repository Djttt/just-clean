# 开发指南（SpacePilot AI）

面向日常开发的环境搭建、构建、代码生成与调试说明。
产品与设计决策见仓库根目录 `Claude.md`。

## 1. 环境要求

| 工具 | 版本 | 说明 |
|---|---|---|
| Rust | ≥ 1.99 | workspace 使用 resolver 2 |
| Flutter | stable 3.50+（Dart 3.14） | 含 `material_ui` 包（新模板不再默认 material） |
| flutter_rust_bridge_codegen | 2.13.0 | 是 **cargo 二进制 crate**，不在 pub.dev 上 |

```console
cargo install flutter_rust_bridge_codegen --version 2.13.0
```

Flutter SDK 若解压在 `~/flutter`，把下面加入 `~/.bashrc`：

```console
export PATH="$HOME/flutter/bin:$PATH"
```

## 2. 平台依赖

- **Linux**（开发机即此平台）：跑 UI 需要
  ```console
  sudo apt install -y cmake ninja-build libgtk-3-dev
  ```
  只跑 `cargo test` / `flutter test`（含 FFI 集成测试）**不需要**这些依赖。
- **macOS**：Xcode + CocoaPods。`flutter run -d macos` 时 Runner 会自动执行
  `crates/ffi` 的 cargo build（frb 官方 Runner 接线方式，需在 macOS 上首次验证）。
- **Windows**：MSVC Build Tools。`flutter run -d windows` 时 CMake 调用 cargo
  产出 `rust_lib_spacepilot_desktop.dll`（同样待在 Windows 上首次验证）。

Linux 侧我们已在 `apps/desktop/linux/CMakeLists.txt` 末尾手动接好 Rust 块：
cmake 每次构建都会执行 `cargo build --release --lib`（workspace 根 target 目录），
把 `.so` 链接进 runner 并安装到 bundle 的 `lib/`。

## 3. 日常命令

```console
# —— Rust ——
cargo test --workspace                 # 全部 Rust 测试（30 个）
cargo build --release -p ffi           # 产出 cdylib，供 Dart 集成测试
cargo clippy --workspace --all-targets # 静态检查

# —— Dart（在 apps/desktop 下）——
flutter analyze                        # 应输出 No issues found!
flutter test                           # widget + 纯逻辑测试（不需原生库）

# 带真实 Rust 库的 FFI 集成测试（先 cargo build --release -p ffi）：
SPACEPILOT_FFI_LIB=../../target/release/librust_lib_spacepilot_desktop.so flutter test

# —— 运行桌面应用 ——
flutter run -d linux                   # 需要 §2 的 GTK/cmake
```

`test/ffi_integration_test.dart` 只有在设置了 `SPACEPILOT_FFI_LIB` 时才会跑
真实 Dart→Rust 调用（否则自动 skip），这样 CI 没编好原生库也不会红。

## 4. flutter_rust_bridge 代码生成

调用链：`Dart (lib/src/rust/api.dart, 生成) → Rust (crates/ffi/src/api/mod.rs, 手写)`。

- 只在 `crates/ffi/src/api/` 里写需要暴露给 Dart 的函数/类型，
  需要 frb 处理的类型加 `#[frb]` 标注。
- 改完后重新生成：
  ```console
  ./scripts/generate_frb.sh
  ```
  核心命令（脚本内即此）：
  ```console
  flutter_rust_bridge_codegen generate \
    -r "crate::api" -d "apps/desktop/lib/src/rust" --rust-root "crates/ffi"
  ```
  注意输入写 `crate::api`（写 `crate::api::mod` 会生成空 API）。
- `lib/src/rust/` 下的文件是生成物，**不要手改**；Dart 侧业务代码通过
  `lib/data/disk_api.dart` 的 Repository 抽象包一层再消费。
- frb 禁止二次初始化：应用入口 `main()` 里 `await RustLib.init()`；
  测试里若需加载外部 `.so`，用 `RustLib.init(externalLibrary: ...)` 且只调一次
  （`setUpAll`）。

## 5. SQLite

- Schema 在 `migrations/001_initial.sql`（= Claude.md §5.3 的 15 张表）。
- `crates/core/database`：`open(path)` / `open_in_memory()` + `migrate()`，
  用 `PRAGMA user_version` 做版本化迁移，WAL + 外键开启。
- 新增迁移：加 `migrations/002_xxx.sql`，把 `SCHEMA_VERSION` +1 并 `include_str!`，
  保持 `migrate` 按版本顺序在事务里执行。

## 6. 扫描引擎（Sprint 1）

调用链：`ScanPage(UI) → ScanController(200ms Timer 轮询) → frb → crates/ffi
→ task_manager(后台线程) → scanner(WalkDir) → database/scan_store(批量事务)`。

- **进度模型**：扫描线程把 scanner 的批量事件写进共享快照
  （`TaskManager::snapshot`），Dart 每 200ms 轮询一次；终态
  （completed/cancelled/failed）后自动停表。不采用每文件回调，避免 FFI 风暴。
- **状态机**（与 `scan_tasks.status` 列一致，Rust `task_manager::status` /
  Dart `ScanStatus` 双端枚举需保持同步）：
  `queued → running ⇄ paused → cancelling → cancelled | completed`，DB 异常 → `failed`。
- **暂停实现**：`ScanControl` 用 Mutex+Condvar 阻塞扫描循环；取消是原子标志，
  暂停中也能被取消唤醒。
- **入库**：每 ≤2000 条一个事务写 `file_entries`；任务行记录
  `files_scanned / bytes_scanned / errors_count / started_at / completed_at`。
  字节数只统计普通文件；目录与符号链接入库但不计字节。
- **默认路径**：数据库 `~/.spacepilot/spacepilot.db`（`defaultDbPath()`），
  默认扫描目录 = 用户主目录（`defaultScanRoot()`）。
  注意：把数据库文件放进被扫描目录内部会被计入统计（测试特意分开放）。

## 7. 已知注意事项

- Flutter 3.50 起模板不再默认 `package:flutter/material.dart`，本项目统一用
  `package:material_ui/material_ui.dart`。
- `u64` 过 FFI 到 Dart 是 `BigInt`；`Vec<i64>` 元素也是 `BigInt`，
  断言前先 `.map((e) => e.toInt())`。
- frb 在 `crates/ffi/src/lib.rs` 顶部注入 `mod frb_generated;`，
  模块文档注释 `//!` 必须放在它之前（否则 E0753）；
  `crates/ffi/Cargo.toml` 的 `[lints.rust] check-cfg` 已声明 `cfg(frb_expand)`。
- flutter_riverpod 3.x 已移除 `StateNotifier` 导出：状态控制器统一用
  `Notifier` + `NotifierProvider`（见 `features/scan/scan_controller.dart`）。
- P0 CLI（`crates/cli`，`just-clean scan`）仍可独立使用；
  其逻辑将随 Sprint 2/3 逐步迁入 `crates/core/*`。


## 跨平台构建与 CI（Sprint 6）

- `./scripts/build_rust.sh`：release 编 Rust 核心（`crates/ffi` cdylib）。
- `./scripts/build_macos.sh` / `./scripts/build_windows.ps1`：对应平台
  `flutter build`；平台语义（回收站/权限）见 `docs/PLATFORM.md`。
- CI：`.github/workflows/ci.yml`，ubuntu/macOS/Windows 矩阵跑
  `cargo test --workspace` + `flutter analyze` + `flutter test`；
  Dart FFI 集成测试仍由 `SPACEPILOT_FFI_LIB` 门控。
- 系统回收站模式：设置 → 清理方式（默认「移入隔离区」，可选
  「移入系统回收站」= macOS 废纸篓 / Windows 回收站 / Linux freedesktop）。

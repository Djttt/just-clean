# SpacePilot AI（智能磁盘管家）

Flutter Desktop + Rust Core 的跨平台磁盘空间管理软件（设计见 `Claude.md`）。
本仓库是 Monorepo：Flutter 应用在 `apps/desktop`，Rust 工作区在 `crates/`。

当前进度 = **Sprint 0 / 第一周**（技术底座）：

- [x] Flutter 桌面项目初始化（`apps/desktop`，linux/macos/windows）
- [x] Rust Workspace 初始化（按 Claude.md §6.1 目录 + §6.2 crate 职责）
- [x] flutter_rust_bridge 集成（codegen 流程脚本化，见下）
- [x] Rust 获取磁盘信息（`crates/core/storage`，sysinfo）
- [x] Flutter 展示磁盘信息（首页磁盘概览 + 使用率条）
- [x] SQLite 初始化（`crates/core/database` + `migrations/001_initial.sql`）
- [x] Dart↔Rust 通信测试（真实 FFI 集成测试 + widget 测试）

另有先前完成的 **P0 CLI**（`crates/cli`，just-clean）：规则扫描 + 回收站 + 手动确认，
它验证的扫描/排除/回收站逻辑将逐步迁入 scanner/rules/quarantine 等 crate。

## 目录结构（对齐 Claude.md §6.1）

```
apps/desktop/          Flutter 应用（Riverpod；lib/features/dashboard 为首页）
  lib/src/rust/        frb codegen 生成（勿手改，改 crates/ffi/src/api 后重新生成）
crates/
  core/{scanner,analyzer,duplicate,rules,cleaner,quarantine,storage,database,ai_runtime,task_manager}
  platform/{platform_common,platform_macos,platform_windows}
  ffi/                 frb API（get_disk_infos / init_database）
  cli/                 just-clean P0 CLI
migrations/            SQLite Schema（001 = Claude.md §5.3）
scripts/generate_frb.sh  可重复的代码生成流程
```

## 开发环境

- Rust ≥ 1.99（workspace resolver 2）
- Flutter stable 3.50+（本机安装在 `~/flutter`，需加入 PATH）
- 一次性工具：
  ```console
  cargo install flutter_rust_bridge_codegen --version 2.13.0
  ```
- 本机跑 Linux 桌面 UI 还需要（无 sudo 时先跳过，测试不需要）：
  ```console
  sudo apt install -y cmake ninja-build libgtk-3-dev
  ```

## 常用命令

```console
# Rust
cargo test --workspace                      # 全部 Rust 测试
cargo build --release -p ffi                # 产出 cdylib（Dart 集成测试用）

# Dart（apps/desktop 下）
flutter analyze
flutter test                                # widget/format 测试（无需原生库）
SPACEPILOT_FFI_LIB=../../target/release/librust_lib_spacepilot_desktop.so \
  flutter test                              # 追加真实 Dart→Rust 调用测试

# 改了 crates/ffi/src/api 之后重新生成桥接代码
./scripts/generate_frb.sh

# 运行桌面应用（需 GTK/cmake，见上）
flutter run -d linux
```

## 安全原则（继承自设计文档）

- 规则引擎独立于 AI；清理必须经过策略引擎 + 用户确认。
- AI 没有直接删除文件的权限。
- 本地数据优先：文件内容与路径默认不上传云端。

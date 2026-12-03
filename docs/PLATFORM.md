# 跨平台适配说明（Sprint 6）

SpacePilot AI 目标平台为 macOS 与 Windows（Linux 作为开发与 CI 平台）。
平台差异全部收敛在 `trash` crate、`crates/platform/*` 与本文档；业务代码
（scanner/analyzer/cleaner/ai_runtime）不做 `cfg(target_os)` 分支。

## 一、清理方式（两种，用户可在「设置」选择）

| | 隔离区（默认，推荐） | 系统回收站 |
|---|---|---|
| 去向 | `~/.spacepilot/quarantine/<隔离项id>__<文件名>` | macOS 废纸篓 / Windows 回收站 / Linux `~/.local/share/Trash` |
| 恢复 | 应用内一键恢复（哈希校验 + 不覆盖原位置） | **请到系统 UI 恢复**（访达 / 回收站） |
| 彻底删除 | 应用内 purge | 系统 UI 清空回收站 |
| DB 记录 | status=`quarantined`，quarantine_path 有值 | status=`trashed`，quarantine_path=NULL |
| 操作日志 | operation_type=`quarantine` | operation_type=`native_trash` |
| 审计 | 记录 sha256 + 原始位置 + 大小 | 同左 |

实现：`quarantine::TrashMover` trait + `SystemTrash`（`trash` crate 5.4：
macOS=Finder API，Windows=IFileOperation（内部 STA 线程），
Linux=freedesktop Trash 规范纯 Rust，无需 dbus）。
`cleaner::execute_with*` 三件套：`execute`（旧签名=隔离区）、
`execute_with_mode`、`execute_with`（注入 mover，单测用）。

对「系统回收站」条目调用应用内恢复/删除会得到明确提示，不会静默失败：
「文件在系统回收站中，请在系统回收站里恢复」。

## 二、权限

- **扫描/清理前预检**：`platform_common::probe_directory` = `read_dir` +
  真实试写探针文件（比权限位准确，覆盖只读挂载/NFS/TCC 场景）。
  扫描页「测试权限」按钮走 FFI `probe_directory`。
- **macOS**：读取其它 App 的沙盒容器 / 系统卷需要「完整磁盘访问权限」
  （系统设置 → 隐私与安全性）；被 TCC 拒绝时表现为 EPERM，扫描按
  「权限异常」跳过并计数（Sprint 1 已实现）。App Store 分发需加
  `com.apple.security.files.user-selected.read-write` entitlement（Sprint 7 签名时定）。
- **Windows**：用户目录无需提权；清理系统位置（Program Files 等）需要
  管理员权限——默认禁区规则已把这些排除。长路径注意 `\\?\` 前缀（Sprint 7 测试项）。
- **Linux**：XDG Trash 要求目标与 `$HOME` 的 Trash 同文件系统，
  `trash` crate 自动跨设备复制。

## 三、构建与打包

```bash
./scripts/build_rust.sh      # 只编 Rust 核心（release cdylib）
./scripts/build_macos.sh     # cargo + flutter build macos --release → .app
./scripts/build_windows.ps1  # cargo + flutter build windows --release → runner 目录
```

- Linux 开发运行：`flutter run -d linux`（需 cmake/ninja/libgtk-3-dev，
  `linux/CMakeLists.txt` 内置 cargo 步骤自动编 `crates/ffi`）。
- macOS/Windows Runner 树自 Sprint 0 未在真机构建过：首次构建时验证
  「Runner 是否自动触发 cargo 编译 frb cdylib」，失败则在 build phase
  里显式调用 `scripts/build_rust.sh`。
### Sprint 7：签名 / 公证 / 安装包 / 更新（骨架已就位，真机执行）

- macOS：`build_macos.sh` 支持可选签名+公证——设 `SIGN_IDENTITY`
  （codesign，`--options runtime` + Release.entitlements）再设
  `NOTARY_PROFILE`（notarytool submit + stapler staple）即启用；
  不设则跳过、产物仅本机可跑。.dmg 封装留给真机流水线。
- Windows：`packaging/windows/setup.iss`（Inno Setup 6 骨架），
  `ISCC packaging\windows\setup.iss` → `dist\SpacePilotAI-<ver>-win64-setup.exe`。
- 更新机制（MVP）：设置页「关于」→ 检查更新，Rust 侧 GET JSON feed
  （默认 `https://spacepilot.arkenage.com/releases/latest.json`，可用
  设置键 `update.feed_url` 覆盖），只展示「有新版本 + 说明」，不自动下载安装。
- 一致性检查：设置页「关于」→ 一致性检查（隔离目录 ↔ DB ↔ 操作日志，
  只读报告孤儿文件/丢失记录/崩溃残留的 running 操作）。

## 四、CI

`.github/workflows/ci.yml`：ubuntu / macOS / Windows 矩阵，
`cargo test --workspace` + `flutter analyze` + `flutter test`。
- Dart 侧 FFI 集成测试用 `SPACEPILOT_FFI_LIB` 门控（未设自动跳过）。
- Rust 真实回收站冒烟测试（`system_trash_smoke_*`）仅在 Linux 运行；
  macOS/Windows runner 上回收站依赖 GUI 会话，留给真机验收。

## 五、真机验收清单（Sprint 7 前完成）

- [ ] macOS：清理 1 个用户确认的文件 → 出现在访达废纸篓，元信息原路径正确
- [ ] macOS：从废纸篓手动放回 → 应用隔离区页状态仍显示「系统回收站」（已知不对称，见 §一）
- [ ] macOS：Full Disk Access 拒绝时扫描不崩、错误计数增加
- [ ] Windows：清理 → 回收站可见原始位置；恢复行为同 macOS
- [ ] Windows：长路径（>260 字符）目录扫描
- [ ] Windows：网络盘（映射盘符）probe 与清理
- [ ] 两平台：`flutter build` 产物能启动并调用 Rust（Sprint 0 验收的重验）
- [ ] macOS：设 SIGN_IDENTITY/NOTARY_PROFILE 后脚本能签名+公证+staple
- [ ] Windows：ISCC 出安装包、安装后能从开始菜单启动并跑通一次扫描
- [ ] 两平台：设置页「检查更新」在有/无网络下表现正常（失败不阻塞核心功能）
- [ ] 两平台：设置页「一致性检查」人为制造孤儿文件后能报出来

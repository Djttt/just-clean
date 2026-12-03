//! 隔离区文件原语（Sprint 3，Claude.md §3 Verify & Audit）。
//!
//! 只做「移动 / 复制后删源 / 单文件删除」，绝不递归删除用户目录
//! （Claude.md：不要自行递归删除用户目录来模拟回收站）。
//! Sprint 6 起支持系统回收站（macOS Trash / Windows Recycle Bin，Linux
//! freedesktop）：`TrashMover` trait 注入式抽象，真实实现 `SystemTrash`
//! 走 `trash` crate；DB 记录结构不变（status="trashed"，quarantine_path=NULL）。

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// 系统回收站搬运抽象（注入式：生产 `SystemTrash`，测试 fake）。
pub trait TrashMover {
    /// 把文件移入操作系统回收站；失败返回用户可读原因。
    fn move_to_trash(&self, path: &Path) -> Result<(), String>;
}

/// 真实实现：trash crate（macOS=Finder API，Windows=IFileOperation，
/// Linux=freedesktop Trash 规范，纯 Rust 无需 dbus）。
pub struct SystemTrash;

impl TrashMover for SystemTrash {
    fn move_to_trash(&self, path: &Path) -> Result<(), String> {
        trash::delete(path).map_err(|e| format!("移入系统回收站失败：{e}"))
    }
}

/// 把 `src` 移入隔离区 `<root>/<item_id>__<file_name>`，返回隔离后路径。
///
/// 命名带隔离项 id 前缀：重复文件天然同名，前缀保证隔离区内永不冲突。
/// 跨设备（EXDEV）时退化为「复制 + 删源」，语义不变。
pub fn quarantine_file(src: &Path, root: &Path, item_id: &str) -> io::Result<PathBuf> {
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "路径没有文件名"))?;
    let target = root.join(format!("{item_id}__{}", name.to_string_lossy()));
    fs::create_dir_all(root)?;
    move_file(src, &target)?;
    Ok(target)
}

/// 把隔离文件恢复到 `original`。
///
/// 原位置已被占用 → `ErrorKind::AlreadyExists`（调用方负责转成
/// 用户可读提示，绝不覆盖用户文件）。原父目录不存在时自动重建。
pub fn restore_file(q_path: &Path, original: &Path) -> io::Result<()> {
    if original.exists() {
        return Err(io::Error::new(ErrorKind::AlreadyExists, "原位置已有文件"));
    }
    if let Some(p) = original.parent() {
        fs::create_dir_all(p)?;
    }
    move_file(q_path, original)
}

/// 彻底删除隔离文件（purge）。文件已不存在视为成功。
pub fn purge_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// 恢复 / 删除前的哈希校验（Claude.md §5.4「隔离文件需要校验哈希」）。
/// 记录里没有哈希则跳过校验（返回 true）。
pub fn verify_hash(path: &Path, expected: Option<&str>) -> io::Result<bool> {
    let Some(exp) = expected else {
        return Ok(true);
    };
    Ok(duplicate::sha256_file(path)? == exp)
}

/// rename 优先，跨设备退化为 copy+remove。
fn move_file(src: &Path, target: &Path) -> io::Result<()> {
    match fs::rename(src, target) {
        Ok(()) => Ok(()),
        Err(e) if is_cross_device(&e) => {
            fs::copy(src, target)?;
            fs::remove_file(src)
        }
        Err(e) => Err(e),
    }
}

/// 跨设备错误：unix EXDEV(18)，Windows ERROR_NOT_SAME_DEVICE(17)。
fn is_cross_device(e: &io::Error) -> bool {
    match e.raw_os_error() {
        #[cfg(unix)]
        Some(18) => true,
        #[cfg(windows)]
        Some(17) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        // 测试树放 crate 自己的 target/ 下：/tmp 会被 unix-tmp 规则命中。
        let d = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-q-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src")).unwrap();
        d
    }

    #[test]
    fn quarantine_moves_file_with_id_prefix_name() {
        let d = dir("move");
        let src = d.join("src/report.pdf");
        fs::write(&src, b"hello").unwrap();

        let q = quarantine_file(&src, &d.join("quarantine"), "abc123").unwrap();

        assert!(!src.exists(), "源文件应已移走");
        assert!(q.exists());
        assert_eq!(
            q.file_name().unwrap().to_string_lossy(),
            "abc123__report.pdf",
            "隔离命名 = 隔离项 id 前缀，天然防同名冲突"
        );
        assert_eq!(fs::read(&q).unwrap(), b"hello");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Sprint 7 安全：怪异文件名（空格/中文/多点）也不会逃逸隔离根目录。
    #[test]
    fn quarantine_contains_awkward_file_names() {
        let d = dir("names");
        fs::write(d.join("src/weird name.bin"), b"w").unwrap();
        fs::write(d.join("src/报告 2026·final.bin"), b"r").unwrap();

        let q1 = quarantine_file(&d.join("src/weird name.bin"), &d.join("q"), "id1").unwrap();
        let q2 = quarantine_file(&d.join("src/报告 2026·final.bin"), &d.join("q"), "id2").unwrap();
        for q in [&q1, &q2] {
            assert!(q.starts_with(d.join("q")), "必须留在隔离根目录内");
            assert!(q.exists());
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn same_basename_duplicates_do_not_collide_in_quarantine() {
        let d = dir("collision");
        fs::create_dir_all(d.join("src/a")).unwrap();
        fs::create_dir_all(d.join("src/b")).unwrap();
        fs::write(d.join("src/a/data.bin"), b"x").unwrap();
        fs::write(d.join("src/b/data.bin"), b"y").unwrap();

        let q1 = quarantine_file(&d.join("src/a/data.bin"), &d.join("q"), "id1").unwrap();
        let q2 = quarantine_file(&d.join("src/b/data.bin"), &d.join("q"), "id2").unwrap();

        assert_ne!(q1, q2);
        assert_eq!(fs::read_dir(d.join("q")).unwrap().count(), 2);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn restore_moves_back_and_recreates_missing_parent() {
        let d = dir("restore");
        let original = d.join("src/deep/note.txt");
        fs::create_dir_all(d.join("src/deep")).unwrap();
        fs::write(&original, b"note").unwrap();
        let q = quarantine_file(&original, &d.join("q"), "id1").unwrap();
        // 模拟整个深层目录也没了：恢复时应自动重建父目录。
        fs::remove_dir_all(d.join("src/deep")).unwrap();

        restore_file(&q, &original).unwrap();

        assert!(original.exists());
        assert!(!q.exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn restore_refuses_to_overwrite_existing_file() {
        let d = dir("overwrite");
        let original = d.join("src/f.bin");
        fs::write(&original, b"orig").unwrap();
        let q = quarantine_file(&original, &d.join("q"), "id1").unwrap();
        // 原位置被新文件占住。
        fs::write(&original, b"new occupant").unwrap();

        let err = restore_file(&q, &original).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&original).unwrap(), b"new occupant", "不得覆盖");
        assert!(q.exists(), "拒绝恢复时隔离文件保持原样");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn purge_deletes_and_is_idempotent() {
        let d = dir("purge");
        let f = d.join("src/gone.bin");
        fs::write(&f, b"z").unwrap();

        purge_file(&f).unwrap();
        assert!(!f.exists());
        purge_file(&f).unwrap(); // 二次删除不报错
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn verify_hash_matches_and_rejects() {
        let d = dir("hash");
        let f = d.join("src/h.bin");
        fs::write(&f, b"abc").unwrap();
        let real = duplicate::sha256_file(&f).unwrap();

        assert!(verify_hash(&f, None).unwrap(), "无记录哈希 → 跳过校验");
        assert!(verify_hash(&f, Some(&real)).unwrap());
        assert!(
            !verify_hash(&f, Some("00000000")).unwrap(),
            "内容对不上必须拒绝"
        );
        fs::remove_dir_all(&d).unwrap();
    }

    /// 真实系统回收站冒烟（Linux=freedesktop，与 $HOME 的 Trash 同文件系统）。
    /// mac/win 的回收站交互留给 CI/真机验证（见 docs/PLATFORM.md），这里不跑，
    /// 避免 headless runner 上 Finder/Explorer 抖动带来的假失败。
    #[cfg(target_os = "linux")]
    #[test]
    fn system_trash_smoke_removes_source_on_freedesktop() {
        let d = dir("trash-smoke");
        let f = d.join("src/passed.bin");
        fs::write(&f, b"to trash").unwrap();

        SystemTrash.move_to_trash(&f).expect("freedesktop trash 应可用");
        assert!(!f.exists(), "文件应已进入 ~/.local/share/Trash");
        let _ = fs::remove_dir_all(&d);
    }
}

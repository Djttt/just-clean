//! 平台无关接口定义（Claude.md §6.2）。
//!
//! Sprint 6 落地点：
//! - [`os_label`]：当前操作系统展示名（平台差异收敛在 trash crate 与本 crate，
//!   core 业务代码不做 `cfg(target_os)` 分支）。
//! - [`probe_directory`]：目录权限实测（读 + 试写临时文件），给扫描页授权
//!   预检用；比 metadata 位更准确（macOS TCC、网络盘等场景）。

use std::fs;
use std::io;
use std::path::Path;

/// 当前系统展示名：macOS / Windows / Linux / 其它。
pub fn os_label() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

/// 目录权限探测结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeReport {
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub readable: bool,
    pub writable: bool,
    /// 面向用户的中文摘要（失败原因 / 「可读可写」等）。
    pub message: String,
}

/// 实测目录可读 + 可写（写测试 = 创建并删除一个临时文件）。
pub fn probe_directory(path: &str) -> ProbeReport {
    let p = Path::new(path);
    let mut report = ProbeReport {
        path: path.to_string(),
        exists: false,
        is_dir: false,
        readable: false,
        writable: false,
        message: String::new(),
    };
    match fs::metadata(p) {
        Ok(md) => {
            report.exists = true;
            report.is_dir = md.is_dir();
            if !report.is_dir {
                report.message = "路径不是目录".to_string();
                return report;
            }
        }
        Err(e) => {
            report.message = format!("目录不可访问：{e}");
            return report;
        }
    }
    // 可读：能列目录。
    report.readable = fs::read_dir(p).is_ok();
    // 可写：试写探针文件（比权限位准确，覆盖只读挂载/NFS/TCC）。
    report.writable = write_probe(p).is_ok();
    report.message = match (report.readable, report.writable) {
        (true, true) => "可读可写".into(),
        (true, false) => "可读，但不可写（清理移动文件需要写权限）".into(),
        (false, _) => "不可读：请检查访问权限（macOS 需要在系统设置授予完整磁盘访问）".into(),
    };
    report
}

fn write_probe(dir: &Path) -> Result<(), io::Error> {
    let probe = dir.join(format!(
        ".spacepilot-probe-{}-{}",
        std::process::id(),
        uuid_like_suffix()
    ));
    fs::write(&probe, b"probe")?;
    fs::remove_file(&probe).ok();
    Ok(())
}

/// 探针文件名去重后缀（纳秒时间戳低 32 位即可）。
fn uuid_like_suffix() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-pc-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn os_label_is_recognized() {
        let label = os_label();
        assert!(!label.is_empty());
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        assert!(["macOS", "Windows", "Linux"].contains(&label));
    }

    #[test]
    fn probe_ok_for_writable_dir() {
        let d = temp_dir("ok");
        let r = probe_directory(&d.to_string_lossy());
        assert!(r.exists && r.is_dir && r.readable && r.writable);
        assert_eq!(r.message, "可读可写");
        // 探针文件已自清理。
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn probe_missing_dir() {
        let r = probe_directory("/definitely/not/here-jc");
        assert!(!r.exists);
        assert!(!r.readable && !r.writable);
        assert!(r.message.contains("不可访问"));
    }

    #[test]
    fn probe_file_not_dir() {
        let d = temp_dir("file");
        let f = d.join("a.txt");
        fs::write(&f, b"x").unwrap();
        let r = probe_directory(&f.to_string_lossy());
        assert!(r.exists && !r.is_dir);
        assert_eq!(r.message, "路径不是目录");
        fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn probe_readonly_dir_not_writable() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp_dir("ro");
        fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
        let r = probe_directory(&d.to_string_lossy());
        // root 容器里 0o555 也可能可写，因此只在非 root 断言。
        if std::env::var("USER").as_deref() != Ok("root") {
            assert!(r.readable, "应可读");
            assert!(!r.writable, "0o555 应不可写");
            assert!(r.message.contains("不可写"));
        }
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }
}

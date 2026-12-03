//! 遍历主体：WalkDir 生产者循环（§3.4 扫描引擎设计）。
//!
//! 边界情况处理（Sprint 1 范围内）：
//! - 权限不足 / IO 错误：计数 + 采样路径，跳过继续，不中断整体扫描；
//! - 符号链接与目录环：`follow_links(false)`，链接本身入库但不进入、不计数；
//! - 扫描中被修改：只信 walkdir 已捕获的 metadata，不二次 stat；
//! - 暂停/取消：每处理一个条目检查一次 [`ScanControl`]。

use std::fs::Metadata;
use std::mem;
use std::time::{SystemTime, UNIX_EPOCH};

use walkdir::WalkDir;

use crate::classifier::classify;
use crate::control::ScanControl;
use crate::types::{ScanEvent, ScanFinish, ScanOutcome, ScanProgress, ScanRequest, ScannedEntry};

/// 一批文件记录的最大条数（消费者按批开 SQLite 事务）。
pub const ENTRY_BATCH: usize = 2000;
/// 每访问 N 个条目发一次进度事件。
pub const PROGRESS_EVERY: u64 = 512;
/// 结果中保留的出错路径上限。
pub const ERROR_SAMPLES: usize = 8;

/// 执行扫描。`emit` 收到 [`ScanEvent`]，退出前保证发出一条最终 Progress。
///
/// 同步阻塞函数：放到自己的线程里跑（见 `task_manager`），
/// 通过克隆的 [`ScanControl`] 控制暂停/继续/取消。
pub fn scan(
    req: &ScanRequest,
    control: &ScanControl,
    emit: &mut (dyn FnMut(ScanEvent) + Send),
) -> ScanOutcome {
    let mut o = ScanOutcome::default();
    let mut batch: Vec<ScannedEntry> = Vec::new();
    let mut since_progress: u64 = 0;
    let mut cancelled = false;

    'roots: for root in &req.roots {
        if control.is_cancelled() {
            cancelled = true;
            break 'roots;
        }
        let mut walk = WalkDir::new(root).follow_links(false);
        if let Some(d) = req.max_depth {
            walk = walk.max_depth(d);
        }
        let mut iter = walk.into_iter();
        while let Some(res) = iter.next() {
            if !control.wait_if_paused() {
                cancelled = true;
                break 'roots;
            }
            let entry = match res {
                Ok(e) => e,
                Err(e) => {
                    // 权限不足/IO 错误：记一笔，继续下一个条目。
                    o.errors_count += 1;
                    if o.error_samples.len() < ERROR_SAMPLES {
                        if let Some(p) = e.path() {
                            o.error_samples.push(p.to_string_lossy().into_owned());
                        }
                    }
                    continue;
                }
            };

            let depth = entry.depth();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_hidden = depth > 0 && name.starts_with('.');
            let is_dir = entry.file_type().is_dir();
            let is_symlink = entry.file_type().is_symlink();
            let meta = entry.metadata().ok();

            let counted = req.include_hidden || !is_hidden;
            if counted {
                if is_dir {
                    o.dirs_scanned += 1;
                } else if !is_symlink {
                    // 字节数只统计普通文件；符号链接不重复计。
                    o.files_scanned += 1;
                    o.bytes_scanned += meta.as_ref().map(Metadata::len).unwrap_or(0);
                }
            }
            if !req.include_hidden && is_hidden {
                continue;
            }

            let path = entry.path();
            let (kind, mime) = classify(path, is_dir);
            let (device_id, file_id) = platform_ids(meta.as_ref());
            batch.push(ScannedEntry {
                path: path.to_string_lossy().into_owned(),
                name,
                extension: path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase()),
                mime_type: mime.map(str::to_owned),
                file_type: kind.as_str().to_owned(),
                size_bytes: meta.as_ref().map(Metadata::len).unwrap_or(0),
                created_at: meta.as_ref().and_then(|m| m.created().ok()).map(to_millis),
                modified_at: meta.as_ref().and_then(|m| m.modified().ok()).map(to_millis),
                accessed_at: meta.as_ref().and_then(|m| m.accessed().ok()).map(to_millis),
                device_id,
                file_id,
                is_directory: is_dir,
                is_symlink,
                is_hidden,
            });
            if batch.len() >= ENTRY_BATCH {
                emit(ScanEvent::Entries(mem::take(&mut batch)));
            }

            since_progress += 1;
            if since_progress >= PROGRESS_EVERY {
                since_progress = 0;
                emit(ScanEvent::Progress(ScanProgress {
                    files_scanned: o.files_scanned,
                    dirs_scanned: o.dirs_scanned,
                    bytes_scanned: o.bytes_scanned,
                    errors_count: o.errors_count,
                    current_path: Some(path.to_string_lossy().into_owned()),
                }));
            }
        }
    }

    if !batch.is_empty() {
        emit(ScanEvent::Entries(mem::take(&mut batch)));
    }
    emit(ScanEvent::Progress(ScanProgress {
        files_scanned: o.files_scanned,
        dirs_scanned: o.dirs_scanned,
        bytes_scanned: o.bytes_scanned,
        errors_count: o.errors_count,
        current_path: None,
    }));

    o.finish = if cancelled {
        ScanFinish::Cancelled
    } else {
        ScanFinish::Completed
    };
    o
}

fn to_millis(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn platform_ids(meta: Option<&Metadata>) -> (Option<String>, Option<String>) {
    use std::os::unix::fs::MetadataExt;
    match meta {
        Some(m) => (Some(m.dev().to_string()), Some(m.ino().to_string())),
        None => (None, None),
    }
}

#[cfg(not(unix))]
fn platform_ids(_meta: Option<&Metadata>) -> (Option<String>, Option<String>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// 测试树（相对 root）：
    /// ```text
    /// a.txt        100 B   document
    /// .hidden        7 B   hidden
    /// link.txt   -> a.txt  symlink（不计数）
    /// sub/b.bin   250 B   未知扩展名 → file
    /// sub/deep/c.jpg 50 B image
    /// ```
    fn sample_tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("jc-scan-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub/deep")).unwrap();
        fs::write(root.join("a.txt"), vec![b'x'; 100]).unwrap();
        fs::write(root.join(".hidden"), vec![b'x'; 7]).unwrap();
        fs::write(root.join("sub/b.bin"), vec![b'x'; 250]).unwrap();
        fs::write(root.join("sub/deep/c.jpg"), vec![b'x'; 50]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("a.txt"), root.join("link.txt")).unwrap();
        root
    }

    fn run(req: &ScanRequest, control: &ScanControl) -> (ScanOutcome, Vec<ScannedEntry>, u32) {
        let mut entries = Vec::new();
        let mut progress_ticks = 0;
        let outcome = scan(req, control, &mut |ev| match ev {
            ScanEvent::Entries(batch) => entries.extend(batch),
            ScanEvent::Progress(_) => progress_ticks += 1,
        });
        (outcome, entries, progress_ticks)
    }

    fn req_with(root: &Path, include_hidden: bool) -> ScanRequest {
        ScanRequest {
            roots: vec![root.to_path_buf()],
            max_depth: None,
            include_hidden,
        }
    }

    #[test]
    fn counts_files_dirs_and_bytes() {
        let root = sample_tree("counts");
        let (o, entries, ticks) = run(&req_with(&root, true), &ScanControl::new());
        assert_eq!(o.finish, ScanFinish::Completed);
        // a.txt + .hidden + b.bin + c.jpg；symlink 不计。
        assert_eq!(o.files_scanned, 4);
        // root + sub + deep。
        assert_eq!(o.dirs_scanned, 3);
        assert_eq!(o.bytes_scanned, 100 + 7 + 250 + 50);
        assert_eq!(o.errors_count, 0);
        #[cfg(unix)]
        assert_eq!(entries.len(), 8, "4 文件 + 1 链接 + 3 目录全部入库");
        #[cfg(not(unix))]
        assert_eq!(entries.len(), 7, "4 文件 + 3 目录全部入库");
        assert!(ticks >= 1, "退出前必须有最终进度事件");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn hidden_excluded_when_disabled() {
        let root = sample_tree("hidden");
        let (o, entries, _) = run(&req_with(&root, false), &ScanControl::new());
        assert_eq!(o.files_scanned, 3);
        assert_eq!(o.bytes_scanned, 100 + 250 + 50);
        assert!(entries.iter().all(|e| e.name != ".hidden"));
        // 符号链接本身仍入库（is_symlink 标志），但不计入文件数。
        #[cfg(unix)]
        {
            let link = entries
                .iter()
                .find(|e| e.is_symlink)
                .expect("link.txt 应入库");
            assert!(!link.is_directory);
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn depth_limit_stops_descending() {
        let root = sample_tree("depth");
        let mut req = req_with(&root, false);
        req.max_depth = Some(1); // root + 直接子项
        let (o, entries, _) = run(&req, &ScanControl::new());
        assert_eq!(
            o.files_scanned, 1,
            "只有 a.txt（.hidden 排除，b.bin/c.jpg 太深）"
        );
        assert_eq!(o.dirs_scanned, 2, "root + sub（deep 不再进入）");
        assert!(entries.iter().all(|e| !e.path.ends_with("c.jpg")));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn classification_flags_written_per_entry() {
        let root = sample_tree("classify");
        let (_, entries, _) = run(&req_with(&root, true), &ScanControl::new());
        let by_name = |n: &str| entries.iter().find(|e| e.name == n).unwrap();
        assert_eq!(by_name("a.txt").file_type, "document");
        assert_eq!(by_name("a.txt").extension.as_deref(), Some("txt"));
        assert_eq!(by_name("c.jpg").file_type, "image");
        assert_eq!(by_name("c.jpg").mime_type.as_deref(), Some("image/jpeg"));
        assert_eq!(by_name("b.bin").file_type, "file");
        assert_eq!(by_name(".hidden").file_type, "other");
        assert!(by_name(".hidden").is_hidden);
        assert!(by_name("sub").is_directory);
        let a = by_name("a.txt");
        assert!(a.modified_at.unwrap() > 0, "mtime 应为有效毫秒时间戳");
        #[cfg(unix)]
        assert!(
            a.file_id.is_some() && a.device_id.is_some(),
            "unix 应带 dev/ino"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unreadable_root_is_error_not_crash() {
        let missing = std::env::temp_dir().join(format!("jc-scan-missing-{}", std::process::id()));
        let (o, _, _) = run(&req_with(&missing, true), &ScanControl::new());
        assert_eq!(o.finish, ScanFinish::Completed);
        assert!(o.errors_count >= 1);
        assert!(!o.error_samples.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn permission_denied_dir_counted_and_scan_continues() {
        use std::os::unix::fs::PermissionsExt;
        let root = sample_tree("perm");
        let locked = root.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("inside.dat"), vec![b'x'; 42]).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let (o, _, _) = run(&req_with(&root, true), &ScanControl::new());
        let can_read = fs::read_dir(&locked).is_ok();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(o.finish, ScanFinish::Completed, "权限错误不应中断扫描");
        if can_read {
            // root 用户无视权限位：应全部统计到。
            assert_eq!(o.errors_count, 0);
            assert_eq!(o.files_scanned, 5, "含 locked/inside.dat");
        } else {
            assert_eq!(o.errors_count, 1, "locked/ 目录应记一次错误");
            assert_eq!(o.files_scanned, 4, "inside.dat 因权限不可见");
            assert!(o.error_samples.iter().any(|p| p.contains("locked")));
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cancel_before_start_returns_cancelled() {
        let root = sample_tree("cancel0");
        let control = ScanControl::new();
        control.cancel();
        let (o, entries, _) = run(&req_with(&root, true), &control);
        assert_eq!(o.finish, ScanFinish::Cancelled);
        assert_eq!(o.files_scanned, 0);
        assert!(entries.is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cancel_mid_scan_stops_early() {
        // 生成一个足够大的树，让取消能落在扫描中途。
        let root = std::env::temp_dir().join(format!("jc-scan-big-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for d in 0..20 {
            let dir = root.join(format!("d{d}"));
            fs::create_dir_all(&dir).unwrap();
            for f in 0..50 {
                fs::write(dir.join(format!("f{f}.bin")), b"x").unwrap();
            }
        }
        let control = ScanControl::new();
        let outcome = scan(&req_with(&root, true), &control, &mut |ev| {
            if let ScanEvent::Progress(_) = ev {
                control.cancel(); // 第一个进度点（≈512 条）处取消
            }
        });
        assert_eq!(outcome.finish, ScanFinish::Cancelled);
        assert!(
            outcome.files_scanned < 1000,
            "应提前停止，实得 {}",
            outcome.files_scanned
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// Sprint 7 性能基准（`cargo test --release -- --ignored`）：
    /// 40 目录 × 500 文件 = 2 万条，量扫描吞吐与峰值内存。
    #[test]
    #[ignore = "性能基准：手动/发布前运行"]
    fn bench_scan_20k_files() {
        let root = std::env::temp_dir().join(format!("jc-bench-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let t0 = std::time::Instant::now();
        for d in 0..40 {
            let dir = root.join(format!("d{d:02}"));
            fs::create_dir_all(&dir).unwrap();
            for i in 0..500 {
                fs::write(dir.join(format!("f{i:03}.dat")), [b'x'; 512]).unwrap();
            }
        }
        let build = t0.elapsed();

        let t = std::time::Instant::now();
        let (o, _, _) = run(&req_with(&root, true), &ScanControl::new());
        let scan = t.elapsed();
        assert_eq!(o.finish, ScanFinish::Completed);
        assert_eq!(o.files_scanned, 20_000);

        #[cfg(target_os = "linux")]
        let hwm_kb: u64 = {
            let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
            status
                .lines()
                .find_map(|l| {
                    l.strip_prefix("VmHWM:")
                        .and_then(|v| v.trim().trim_end_matches(" kB").parse().ok())
                })
                .unwrap_or(0)
        };
        #[cfg(not(target_os = "linux"))]
        let hwm_kb = 0u64;

        println!(
            "BENCH scan: 20k files in {scan:.2?} ({:.0} files/s) | tree build {build:.2?} | peak RSS {hwm_kb} kB",
            20_000.0 / scan.as_secs_f64()
        );
        assert!(scan.as_secs_f64() < 60.0, "2 万文件扫描超 60s，需调查");
        fs::remove_dir_all(&root).unwrap();
    }

    /// Sprint 7 安全：目录里指向祖自身的符号链接不能造成无限环。
    #[cfg(unix)]
    #[test]
    fn symlink_dir_cycle_terminates_and_not_traversed() {
        let root = std::env::temp_dir().join(format!("jc-scan-cycle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("work")).unwrap();
        fs::write(root.join("work/one.txt"), b"12345").unwrap();
        std::os::unix::fs::symlink(&root, root.join("work/loop")).unwrap();

        let (o, entries, _) = run(&req_with(&root, true), &ScanControl::new());
        assert_eq!(o.finish, ScanFinish::Completed, "必须正常终止");
        assert_eq!(o.files_scanned, 1, "符号链接目录不进入、不计数");
        assert_eq!(o.dirs_scanned, 2, "root + work");
        let link = entries
            .iter()
            .find(|e| e.name == "loop")
            .expect("链接本身仍入库");
        assert!(link.is_symlink);
        fs::remove_dir_all(&root).unwrap();
    }
}

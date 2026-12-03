use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

/// Collect the set of paths currently held open (or mapped, or used as
/// cwd/exe/root) by any process visible under /proc.
///
/// Linux-only. On other platforms this returns an empty set, which makes the
/// "in use" exclusion rule a no-op instead of a failure. Paths are canonical
/// as reported by /proc (symlink-resolved targets).
pub fn collect_in_use_paths() -> HashSet<PathBuf> {
    let mut set = HashSet::new();
    let Ok(procs) = fs::read_dir("/proc") else {
        return set;
    };
    for proc in procs.flatten() {
        let pid = proc.file_name();
        if !pid.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let base = proc.path();
        collect_fd_dir(&base.join("fd"), &mut set);
        collect_maps(&base.join("maps"), &mut set);
        for extra in ["cwd", "root", "exe"] {
            if let Ok(target) = fs::read_link(base.join(extra)) {
                set.insert(target);
            }
        }
    }
    set
}

fn collect_fd_dir(dir: &PathBuf, set: &mut HashSet<PathBuf>) {
    let Ok(fds) = fs::read_dir(dir) else {
        return; // EACCES on other users' processes — skip silently.
    };
    for fd in fds.flatten() {
        if let Ok(target) = fs::read_link(fd.path()) {
            set.insert(target);
        }
    }
}

fn collect_maps(path: &PathBuf, set: &mut HashSet<PathBuf>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        // Format: `addr perms offset dev inode path`. The path column is
        // optional and itself may contain spaces, so skip exactly five
        // whitespace-separated fields and keep the remainder verbatim.
        let mut rest = line;
        for _ in 0..5 {
            rest = rest.trim_start();
            match rest.find(' ') {
                Some(i) => rest = &rest[i + 1..],
                None => {
                    rest = "";
                    break;
                }
            }
        }
        let rest = rest.trim_start();
        if rest.starts_with('/') {
            set.insert(PathBuf::from(rest));
        }
    }
}

/// Whether `path` (already canonical) appears in the in-use set.
pub fn is_in_use(path: &std::path::Path, in_use: &HashSet<PathBuf>) -> bool {
    in_use.contains(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// /proc 探测只在 Linux 存在（mac/win 上是文档化的 no-op），
    /// 真实回收行为在 macOS/Windows 走真机验收，不在单测里假失败。
    #[cfg(target_os = "linux")]
    #[test]
    fn detects_open_file_of_current_process() {
        let dir = std::env::temp_dir();
        let file = dir.join(format!("just-clean-inuse-{}-{}", std::process::id(), line!()));
        fs::write(&file, b"x").unwrap();
        let _handle = fs::File::open(&file).unwrap();

        let set = collect_in_use_paths();
        let canonical = fs::canonicalize(&file).unwrap();
        assert!(set.contains(&canonical), "{canonical:?} not in in-use set");

        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn parses_maps_line() {
        let dir = std::env::temp_dir().join(format!("jc-maps-{}", line!()));
        fs::create_dir_all(&dir).unwrap();
        let maps = dir.join("maps");
        fs::write(
            &maps,
            "7f0000  r-xp 00001000 08:01 1234 /usr/lib/libc.so.6\n\
             7f0001  rw-p 00000000 00:00 0 \n\
             7f0002  r--p 00000000 00:05 999 [anon:foo bar]\n",
        )
        .unwrap();
        let mut set = HashSet::new();
        collect_maps(&maps, &mut set);
        assert!(set.contains(&PathBuf::from("/usr/lib/libc.so.6")));
        assert!(!set.iter().any(|p| p.to_string_lossy().starts_with('[')));
        fs::remove_dir_all(&dir).unwrap();
    }
}

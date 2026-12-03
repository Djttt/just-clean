use std::collections::HashSet;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::Config;
use crate::inuse;

/// Deterministic reason a visited path is NOT a cleanup candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exclusion {
    /// Path lives under a protected prefix (system dir, document dir, …).
    Protected(PathBuf),
    /// Held open / mapped / cwd of a live process.
    InUse,
    /// The trash directory itself.
    InTrash,
    /// Dot-file and `include_hidden = false`.
    Hidden,
    /// Smaller than `min_size_bytes`.
    TooSmall(u64),
    /// Modified within the last `min_age_days`.
    TooRecent,
    /// Not a regular file (symlink, socket, fifo, device).
    NotRegular,
}

impl Exclusion {
    pub fn label(&self) -> &'static str {
        match self {
            Exclusion::Protected(_) => "protected dir",
            Exclusion::InUse => "in use",
            Exclusion::InTrash => "in trash",
            Exclusion::Hidden => "hidden",
            Exclusion::TooSmall(_) => "too small",
            Exclusion::TooRecent => "too recent",
            Exclusion::NotRegular => "not a regular file",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScanItem {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: SystemTime,
    pub excluded: Option<Exclusion>,
}

impl ScanItem {
    pub fn is_candidate(&self) -> bool {
        self.excluded.is_none()
    }
}

pub struct ScanOutcome {
    /// Every visited file, candidate or excluded, in walk order.
    pub items: Vec<ScanItem>,
    /// Roots that were skipped wholesale, with the reason.
    pub skipped_roots: Vec<(PathBuf, Exclusion)>,
    /// Subdirectories skipped without descending (protected / hidden); their
    /// files therefore never appear in `items`.
    pub skipped_dirs: Vec<(PathBuf, Exclusion)>,
}

impl ScanOutcome {
    pub fn candidates(&self) -> impl Iterator<Item = &ScanItem> {
        self.items.iter().filter(|i| i.is_candidate())
    }
}

pub struct Scanner<'a> {
    cfg: &'a Config,
    in_use: &'a HashSet<PathBuf>,
    trash_dir: PathBuf,
    /// Max depth below each root (root itself = 0). `None` = unlimited.
    depth: Option<usize>,
    /// `cfg.protected_dirs` canonicalized once. Scan paths come out of a
    /// canonicalized root, so prefixes must be canonical too — otherwise
    /// macOS (`/var` → `/private/var` symlinked temp/home) and Windows
    /// (`\\?\` verbatim prefix) silently stop matching. Unresolvable entries
    /// (missing dir) are kept verbatim and simply never match.
    protected: Vec<PathBuf>,
}

impl<'a> Scanner<'a> {
    pub fn new(
        cfg: &'a Config,
        in_use: &'a HashSet<PathBuf>,
        trash_dir: PathBuf,
    ) -> Self {
        let protected = cfg
            .protected_dirs
            .iter()
            .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
            .collect();
        Self { cfg, in_use, trash_dir, depth: None, protected }
    }

    /// Limit how many directory layers below each root are walked
    /// (`Some(1)` = the root's direct children only).
    pub fn with_depth(mut self, depth: Option<usize>) -> Self {
        self.depth = depth;
        self
    }

    /// Walk `roots`, classify every file as candidate or excluded.
    pub fn scan(&self, roots: &[PathBuf]) -> ScanOutcome {
        let mut items = Vec::new();
        let mut skipped_roots = Vec::new();
        let mut skipped_dirs = Vec::new();
        let now = SystemTime::now();

        for root in roots {
            let Ok(root) = std::fs::canonicalize(root) else {
                continue; // missing root: nothing to walk
            };
            if let Some(exc) = self.root_exclusion(&root) {
                skipped_roots.push((root, exc));
                continue;
            }

            let mut walk = walkdir::WalkDir::new(&root).follow_links(false);
            if let Some(d) = self.depth {
                walk = walk.max_depth(d);
            }
            let mut iter = walk.into_iter();
            while let Some(entry) = iter.next() {
                let Ok(entry) = entry else { continue };
                let path = entry.path();
                if entry.file_type().is_dir() {
                    if path != root {
                        if let Some(exc) = self.dir_exclusion(path) {
                            iter.skip_current_dir();
                            skipped_dirs.push((path.to_path_buf(), exc));
                        }
                    }
                    continue;
                }
                let meta = match entry.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let excluded = self.classify_file(path, &meta, now);
                items.push(ScanItem {
                    path: path.to_path_buf(),
                    size: meta.len(),
                    mtime: meta_modified(&meta),
                    excluded,
                });
            }
        }
        ScanOutcome { items, skipped_roots, skipped_dirs }
    }

    /// Exclusion applied to a whole root (before descending).
    fn root_exclusion(&self, root: &Path) -> Option<Exclusion> {
        if self.is_protected(root) {
            Some(Exclusion::Protected(root.to_path_buf()))
        } else if root.starts_with(&self.trash_dir) {
            // Walking the trash (or something inside it) would clean the trash.
            // A trash nested *inside* the root is fine: its subtree is skipped
            // by `is_excluded_dir` during the walk.
            Some(Exclusion::InTrash)
        } else {
            None
        }
    }

    /// Directory-level exclusion → skip the whole subtree.
    fn dir_exclusion(&self, path: &Path) -> Option<Exclusion> {
        if let Some(prefix) = self.protected_prefix(path) {
            return Some(Exclusion::Protected(prefix.clone()));
        }
        if path.starts_with(&self.trash_dir) || self.trash_dir.starts_with(path) {
            return Some(Exclusion::InTrash);
        }
        if !self.cfg.include_hidden && is_hidden(path) {
            return Some(Exclusion::Hidden);
        }
        None
    }

    fn is_protected(&self, path: &Path) -> bool {
        self.protected_prefix(path).is_some()
    }

    fn protected_prefix(&self, path: &Path) -> Option<&PathBuf> {
        self.protected.iter().find(|p| path.starts_with(p))
    }

    fn classify_file(&self, path: &Path, meta: &Metadata, now: SystemTime) -> Option<Exclusion> {
        if !meta.is_file() {
            return Some(Exclusion::NotRegular);
        }
        if let Some(prefix) = self.protected_prefix(path) {
            return Some(Exclusion::Protected(prefix.clone()));
        }
        if path.starts_with(&self.trash_dir) {
            return Some(Exclusion::InTrash);
        }
        if !self.cfg.include_hidden && is_hidden(path) {
            return Some(Exclusion::Hidden);
        }
        if inuse::is_in_use(path, self.in_use) {
            return Some(Exclusion::InUse);
        }
        if meta.len() < self.cfg.min_size_bytes {
            return Some(Exclusion::TooSmall(meta.len()));
        }
        if self.cfg.min_age_days > 0 {
            let age_secs = now
                .duration_since(meta_modified(meta))
                .unwrap_or_default()
                .as_secs();
            if age_secs < self.cfg.min_age_days * 86_400 {
                return Some(Exclusion::TooRecent);
            }
        }
        None
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .map(|n| n.to_string_lossy().starts_with('.'))
        .unwrap_or(false)
}

fn meta_modified(meta: &Metadata) -> SystemTime {
    meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Format time since `t` as `Nh`/`Nd`/`Nw`/`Ny` (whichever fits first).
pub fn human_age(t: SystemTime) -> String {
    let Ok(elapsed) = SystemTime::now().duration_since(t) else {
        return "now".to_string();
    };
    let secs = elapsed.as_secs();
    if secs < 3_600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3_600)
    } else if secs < 7 * 86_400 {
        format!("{}d", secs / 86_400)
    } else if secs < 365 * 86_400 {
        format!("{}w", secs / (7 * 86_400))
    } else {
        format!("{}y", secs / (365 * 86_400))
    }
}

/// Format a byte count for humans (binary units).
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Unix seconds of a SystemTime (for manifest serialization).
pub fn to_unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn from_unix(secs: u64) -> SystemTime {
    UNIX_EPOCH + std::time::Duration::from_secs(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "jc-scan-{tag}-{}-{}",
                std::process::id(),
                line!()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }
        fn file(&self, rel: &str, len: usize) -> PathBuf {
            let p = self.dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, vec![b'x'; len]).unwrap();
            p
        }
    }

    fn cfg_for(dir: &Path) -> Config {
        Config {
            clean_roots: vec![dir.to_path_buf()],
            protected_dirs: vec![dir.join("protected")],
            min_size_bytes: 0,
            min_age_days: 0,
            include_hidden: true,
        }
    }

    #[test]
    fn candidates_and_exclusions() {
        let fx = Fixture::new("basic");
        let good = fx.file("app/a.bin", 10);
        let _prot = fx.file("protected/b.txt", 10);
        let _link = {
            #[cfg(unix)]
            std::os::unix::fs::symlink(&good, fx.dir.join("link")).unwrap();
            fx.dir.join("link")
        };

        let cfg = cfg_for(&fx.dir);
        let empty = HashSet::new();
        let scanner = Scanner::new(&cfg, &empty, fx.dir.join("trash"));
        let outcome = scanner.scan(&[fx.dir.clone()]);

        let cand: Vec<_> = outcome.candidates().map(|i| i.path.clone()).collect();
        assert_eq!(cand, vec![std::fs::canonicalize(&good).unwrap()]);
        // The protected subtree is skipped wholesale: b.txt is never visited.
        assert!(!outcome.items.iter().any(|i| i.path.ends_with("b.txt")));
        assert!(outcome
            .skipped_dirs
            .iter()
            .any(|(p, e)| p.ends_with("protected") && *e == Exclusion::Protected(p.clone())));
        // Symlinks are visited but not candidates.（Windows 上 symlink 没创建：
        // cfg(unix) 才断言；Windows 符号链接语义留给真机验收。）
        #[cfg(unix)]
        assert!(outcome
            .items
            .iter()
            .any(|i| i.path.ends_with("link") && i.excluded == Some(Exclusion::NotRegular)));
    }

    /// 依赖 /proc 的 in-use 判定（Linux-only，见 inuse::collect_in_use_paths）。
    #[cfg(target_os = "linux")]
    #[test]
    fn in_use_files_are_excluded() {
        let fx = Fixture::new("inuse");
        let busy = fx.file("app/busy.log", 5);
        let _handle = std::fs::File::open(&busy).unwrap();

        let cfg = cfg_for(&fx.dir);
        let in_use = inuse::collect_in_use_paths();
        let scanner = Scanner::new(&cfg, &in_use, fx.dir.join("trash"));
        let outcome = scanner.scan(&[fx.dir.clone()]);

        let cand: Vec<_> = outcome.candidates().map(|i| i.path.clone()).collect();
        assert!(cand.is_empty(), "busy file should not be a candidate: {cand:?}");
        assert!(outcome
            .items
            .iter()
            .any(|i| i.excluded == Some(Exclusion::InUse)));
    }

    #[test]
    fn size_and_age_thresholds() {
        let fx = Fixture::new("thresholds");
        fx.file("small", 1);
        fx.file("big", 100);

        let cfg = Config {
            min_size_bytes: 10,
            ..cfg_for(&fx.dir)
        };
        let empty = HashSet::new();
        let outcome = Scanner::new(&cfg, &empty, fx.dir.join("trash")).scan(&[fx.dir.clone()]);
        let cand: Vec<_> = outcome.candidates().map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(cand, vec!["big"]);

        // min_age_days = 365 → everything we just wrote is too recent.
        let cfg = Config {
            min_size_bytes: 0,
            min_age_days: 365,
            ..cfg_for(&fx.dir)
        };
        let outcome = Scanner::new(&cfg, &empty, fx.dir.join("trash")).scan(&[fx.dir.clone()]);
        assert_eq!(outcome.candidates().count(), 0);
    }

    #[test]
    fn depth_limits_descend() {
        let fx = Fixture::new("depth");
        fx.file("top.txt", 10);
        fx.file("sub/mid.txt", 10);
        fx.file("sub/deep/low.txt", 10);

        let cfg = cfg_for(&fx.dir);
        let empty = HashSet::new();
        let trash = fx.dir.join("trash");
        let names = |depth: Option<usize>| {
            let mut v: Vec<_> = Scanner::new(&cfg, &empty, trash.clone())
                .with_depth(depth)
                .scan(&[fx.dir.clone()])
                .candidates()
                .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        };
        assert_eq!(names(Some(1)), vec!["top.txt"]);
        assert_eq!(names(Some(2)), vec!["mid.txt", "top.txt"]);
        assert_eq!(names(None), vec!["low.txt", "mid.txt", "top.txt"]);
    }

    #[test]
    fn protected_root_is_skipped_wholesale() {
        let fx = Fixture::new("proot");
        fx.file("f", 1);
        let cfg = Config {
            protected_dirs: vec![fx.dir.clone()],
            ..cfg_for(&fx.dir)
        };
        let empty = HashSet::new();
        let outcome = Scanner::new(&cfg, &empty, fx.dir.join("trash")).scan(&[fx.dir.clone()]);
        assert!(outcome.items.is_empty());
        assert_eq!(outcome.skipped_roots.len(), 1);
    }
}

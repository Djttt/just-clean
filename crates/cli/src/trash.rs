use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::scan::{from_unix, to_unix};

/// One trashed file. `payload` is implicit: `<dir>/entries/<id>/<stored_name>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashEntry {
    pub id: String,
    /// Groups everything moved by one `clean` invocation (undo works per session).
    pub session: String,
    /// Absolute canonical path the file had before trashing.
    pub original: PathBuf,
    pub deleted_at: u64,
    /// Original mtime, so copy-based restore can restore it.
    pub mtime: u64,
    pub size: u64,
}

/// Result of a restore attempt.
#[derive(Debug)]
pub enum RestoreOutcome {
    Restored,
    /// Something already exists at the original path — we never overwrite.
    Conflict,
}

pub struct Trash {
    dir: PathBuf,
}

impl Trash {
    /// Open (creating if needed) the trash rooted at `dir`.
    /// Honors `$JUST_CLEAN_TRASH`, else `<data_dir>/just-clean/trash`.
    pub fn open() -> Result<Self> {
        let dir = std::env::var_os("JUST_CLEAN_TRASH")
            .map(PathBuf::from)
            .or_else(|| dirs::data_dir().map(|d| d.join("just-clean").join("trash")))
            .context("cannot locate a data directory for the trash; set $JUST_CLEAN_TRASH")?;
        let trash = Self { dir };
        fs::create_dir_all(trash.entries_dir())
            .with_context(|| format!("creating trash at {}", trash.dir.display()))?;
        Ok(trash)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn entries_dir(&self) -> PathBuf {
        self.dir.join("entries")
    }

    fn entry_dir(&self, id: &str) -> PathBuf {
        self.entries_dir().join(id)
    }

    fn payload_path(dir: &Path, entry: &TrashEntry) -> PathBuf {
        let name = entry
            .original
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_else(|| "payload".into());
        dir.join(name)
    }

    /// Move `path` into the trash under `session`, returning its entry.
    ///
    /// The original file's mtime and contents are preserved. On a different
    /// filesystem (EXDEV) we fall back to copy+verify+delete; the original is
    /// deleted only after the copy's size matches.
    pub fn move_in(&self, path: &Path, session: &str) -> Result<TrashEntry> {
        let meta = fs::symlink_metadata(path)
            .with_context(|| format!("stating {}", path.display()))?;
        if !meta.is_file() {
            bail!("{} is not a regular file", path.display());
        }
        let entry = TrashEntry {
            id: next_id(),
            session: session.to_string(),
            original: path.to_path_buf(),
            deleted_at: to_unix(SystemTime::now()),
            mtime: to_unix(meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)),
            size: meta.len(),
        };

        let dir = self.entry_dir(&entry.id);
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let payload = Self::payload_path(&dir, &entry);

        match fs::rename(path, &payload).or_else(|e| {
            if is_exdev(&e) {
                copy_then_remove(path, &payload).map_err(io::Error::from)
            } else {
                Err(e)
            }
        }) {
            Ok(()) => {}
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                return Err(e).with_context(|| format!("trashing {}", path.display()));
            }
        }

        let meta_file = dir.join("meta.json");
        let json = serde_json::to_vec_pretty(&entry)?;
        if let Err(e) = fs::write(&meta_file, &json) {
            // The file is already in the trash; losing it silently is worse
            // than leaving it meta-less, so keep it and report.
            eprintln!(
                "warning: could not write {}: {e} (file moved but may be untracked)",
                meta_file.display()
            );
        }
        Ok(entry)
    }

    /// All entries, oldest first.
    pub fn list(&self) -> Result<Vec<TrashEntry>> {
        let mut out = Vec::new();
        let read = match fs::read_dir(self.entries_dir()) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e.into()),
        };
        for child in read.flatten() {
            let meta_file = child.path().join("meta.json");
            match fs::read(&meta_file) {
                Ok(json) => out.push(
                    serde_json::from_slice::<TrashEntry>(&json)
                        .with_context(|| format!("parsing {}", meta_file.display()))?,
                ),
                // Orphan entry dir without meta.json — keep but ignore in list.
                Err(_) => continue,
            }
        }
        out.sort_by(|a, b| a.deleted_at.cmp(&b.deleted_at).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    /// Session id of the most recent trashing, if the trash is not empty.
    pub fn latest_session(&self) -> Result<Option<String>> {
        Ok(self.list()?.last().map(|e| e.session.clone()))
    }

    /// Restore one entry. Never overwrites an existing file at the original path.
    pub fn restore(&self, entry: &TrashEntry) -> Result<RestoreOutcome> {
        let dir = self.entry_dir(&entry.id);
        let payload = Self::payload_path(&dir, entry);
        if !payload.exists() {
            bail!(
                "trash payload missing for entry {} ({})",
                entry.id,
                payload.display()
            );
        }
        if fs::symlink_metadata(&entry.original).is_ok() {
            return Ok(RestoreOutcome::Conflict);
        }
        if let Some(parent) = entry.original.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("recreating {}", parent.display()))?;
        }
        fs::rename(&payload, &entry.original).or_else(|e| {
            if is_exdev(&e) {
                copy_then_remove(&payload, &entry.original)?;
                // rename can't set mtime; copy path needs it restored.
                if let Ok(f) = fs::File::options().write(true).open(&entry.original) {
                    let _ = f.set_modified(from_unix(entry.mtime));
                }
                Ok(())
            } else {
                Err(e)
            }
        })
        .with_context(|| {
            format!(
                "restoring {} -> {}",
                payload.display(),
                entry.original.display()
            )
        })?;
        let _ = fs::remove_dir_all(&dir);
        Ok(RestoreOutcome::Restored)
    }

    /// Restore a whole session, newest entries first (rebuilds hierarchy).
    /// Returns (restored, conflicts).
    pub fn restore_session(&self, session: &str) -> Result<(usize, Vec<TrashEntry>)> {
        let mut entries: Vec<TrashEntry> = self
            .list()?
            .into_iter()
            .filter(|e| e.session == session)
            .collect();
        entries.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then_with(|| b.id.cmp(&a.id)));
        let mut restored = 0;
        let mut conflicts = Vec::new();
        for entry in entries {
            match self.restore(&entry)? {
                RestoreOutcome::Restored => restored += 1,
                RestoreOutcome::Conflict => conflicts.push(entry),
            }
        }
        Ok((restored, conflicts))
    }

    /// Permanently delete everything in the trash.
    pub fn purge(&self) -> Result<usize> {
        let n = self.list()?.len();
        let _ = fs::remove_dir_all(self.entries_dir());
        fs::create_dir_all(self.entries_dir())?;
        Ok(n)
    }
}

fn is_exdev(e: &io::Error) -> bool {
    e.raw_os_error() == Some(EXDEV)
}

#[cfg(target_os = "linux")]
const EXDEV: i32 = 18;
#[cfg(target_os = "macos")]
const EXDEV: i32 = 18;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const EXDEV: i32 = 18;

/// Copy `src` to `dst`, then delete `src`. Verifies the size before deleting.
fn copy_then_remove(src: &Path, dst: &Path) -> io::Result<()> {
    fs::copy(src, dst)?;
    let copied = fs::metadata(dst)?.len();
    if copied != fs::metadata(src)?.len() {
        return bail_size_mismatch(src, dst, copied);
    }
    fs::remove_file(src)
}

fn bail_size_mismatch(src: &Path, dst: &Path, copied: u64) -> io::Result<()> {
    // Leave both copies on disk; report via an io error so callers propagate.
    let msg = format!(
        "size mismatch after copy ({} -> {}, {copied} bytes); both copies kept",
        src.display(),
        dst.display()
    );
    Err(io::Error::new(io::ErrorKind::Other, msg))
}

/// Monotonic-ish unique id: `<unix-secs>-<pid>-<counter>`.
fn next_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let secs = to_unix(SystemTime::now());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{secs}-{}-{n}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_trash(tag: &str) -> Trash {
        let dir = std::env::temp_dir().join(format!(
            "jc-trash-{tag}-{}-{}",
            std::process::id(),
            next_id()
        ));
        let t = Trash { dir: dir.clone() };
        fs::create_dir_all(t.entries_dir()).unwrap();
        t
    }

    fn write_file(path: &Path, bytes: &[u8], mtime: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        let f = fs::File::options().write(true).open(path).unwrap();
        f.set_modified(from_unix(mtime)).unwrap();
    }

    #[test]
    fn round_trip_preserves_path_content_and_mtime() {
        let t = tmp_trash("rt");
        let root = t.dir().with_extension("root");
        let file = root.join("a/b/c.log");
        write_file(&file, b"hello", 1_600_000_000);

        let entry = t.move_in(&fs::canonicalize(&file).unwrap(), "s1").unwrap();
        assert!(!file.exists());
        assert_eq!(t.list().unwrap().len(), 1);

        match t.restore(&entry).unwrap() {
            RestoreOutcome::Restored => {}
            RestoreOutcome::Conflict => panic!("unexpected conflict"),
        }
        assert_eq!(fs::read(&file).unwrap(), b"hello");
        assert_eq!(to_unix(fs::metadata(&file).unwrap().modified().unwrap()), 1_600_000_000);
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(t.dir()).unwrap();
    }

    #[test]
    fn restore_conflicts_instead_of_overwriting() {
        let t = tmp_trash("conflict");
        let file = t.dir().with_extension("root2").join("x.bin");
        write_file(&file, b"original", 1_600_000_000);
        let entry = t.move_in(&fs::canonicalize(&file).unwrap(), "s1").unwrap();

        // Something new took the original path.
        write_file(&file, b"newcomer", 1_700_000_000);
        match t.restore(&entry).unwrap() {
            RestoreOutcome::Conflict => {}
            RestoreOutcome::Restored => panic!("should have conflicted"),
        }
        assert_eq!(fs::read(&file).unwrap(), b"newcomer");
        fs::remove_dir_all(t.dir()).unwrap();
        fs::remove_dir_all(t.dir().with_extension("root2")).unwrap();
    }

    #[test]
    fn session_grouping_and_undo_order() {
        let t = tmp_trash("session");
        let root = t.dir().with_extension("root3");
        let a = root.join("dir/a.txt");
        let b = root.join("dir/b.txt");
        write_file(&a, b"a", 1_600_000_000);
        write_file(&b, b"b", 1_600_000_000);
        t.move_in(&fs::canonicalize(&a).unwrap(), "sA").unwrap();
        t.move_in(&fs::canonicalize(&b).unwrap(), "sA").unwrap();
        let err = t
            .move_in(&fs::canonicalize(&a).unwrap_or_else(|_| a.clone()), "sC")
            .err()
            .expect("moving an already-trashed file must fail");
        assert!(err.to_string().contains("stating"));

        assert_eq!(t.latest_session().unwrap().as_deref(), Some("sA"));
        let (restored, conflicts) = t.restore_session("sA").unwrap();
        assert_eq!(restored, 2);
        assert!(conflicts.is_empty());
        assert!(a.exists() && b.exists());
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(t.dir()).unwrap();
    }

    #[test]
    fn purge_empties_trash() {
        let t = tmp_trash("purge");
        let file = t.dir().with_extension("root4").join("f");
        write_file(&file, b"f", 1_600_000_000);
        t.move_in(&fs::canonicalize(&file).unwrap(), "s1").unwrap();
        assert_eq!(t.purge().unwrap(), 1);
        assert!(t.list().unwrap().is_empty());
        fs::remove_dir_all(t.dir()).unwrap();
        fs::remove_dir_all(t.dir().with_extension("root4")).unwrap();
    }
}

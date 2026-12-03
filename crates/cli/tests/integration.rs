//! End-to-end P0 verification: scan → clean → undo, with reversibility
//! checks (content, path, mtime) and conflict handling.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Windows 路径是反斜杠：塞进 TOML 基本字符串前必须转义，
/// 否则 `D:\Users\...` 的 `\U` 是非法转义，config 解析直接失败。
fn toml_path(p: &Path) -> String {
    p.display().to_string().replace('\\', "\\\\")
}

struct Fixture {
    root: PathBuf, // fake cache root
    trash: PathBuf,
    config: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "jc-it-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = base.join("cache");
        let trash = base.join("trash");
        let config = base.join("config.toml");
        fs::create_dir_all(&root).unwrap();
        let roots_toml = format!("clean_roots = [\"{}\"]", toml_path(&root));
        fs::write(&config, format!("{roots_toml}\nmin_age_days = 0\nmin_size_bytes = 0\n")).unwrap();
        Self { root, trash, config }
    }

    fn file(&self, rel: &str, content: &[u8], mtime: u64) -> PathBuf {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, content).unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(mtime)).unwrap();
        p
    }

    fn cmd(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_just-clean"))
            .args(args)
            .env("JUST_CLEAN_TRASH", &self.trash)
            .env("JUST_CLEAN_CONFIG", &self.config)
            .output()
            .expect("spawn just-clean")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.trash.parent().unwrap());
    }
}

fn stdout(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn full_cycle_is_reversible() {
    let fx = Fixture::new("cycle");
    let a = fx.file("app/a.log", b"aaa", 1_600_000_000);
    let b = fx.file("app/nested/b.bin", b"bbbb", 1_600_000_001);
    let small = fx.file("app/small", b"s", 1_600_000_002); // excluded: 1 B < default? default 0 → candidate

    // scan: three candidates
    let out = fx.cmd(&["scan"]);
    assert!(out.status.success(), "scan failed: {}", stdout(&out));
    let text = stdout(&out);
    assert!(text.contains("a.log") && text.contains("b.bin"));
    assert!(text.contains("3 candidates"), "got: {text}");
    let _ = &small;

    // clean --yes
    let out = fx.cmd(&["clean", "--yes"]);
    assert!(out.status.success(), "clean failed: {}", stdout(&out));
    assert!(stdout(&out).contains("moved 3 file(s)"));
    assert!(!a.exists() && !b.exists());

    // trash list shows them
    let out = fx.cmd(&["trash", "list"]);
    let text = stdout(&out);
    assert!(text.contains("3 entries"), "got: {text}");

    // undo restores everything byte-identical at the original paths
    let out = fx.cmd(&["undo"]);
    assert!(out.status.success(), "undo failed: {}", stdout(&out));
    assert!(stdout(&out).contains("restored 3 file(s)"));
    assert_eq!(fs::read(&a).unwrap(), b"aaa");
    assert_eq!(fs::read(&b).unwrap(), b"bbbb");
    assert_eq!(
        fs::metadata(&a).unwrap().modified().unwrap(),
        UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000)
    );

    // trash is empty again
    let out = fx.cmd(&["trash", "list"]);
    assert!(stdout(&out).contains("empty"));
}

#[test]
fn undo_conflict_never_overwrites() {
    let fx = Fixture::new("conflict");
    let a = fx.file("app/a.log", b"aaa", 1_600_000_000);

    assert!(fx.cmd(&["clean", "--yes"]).status.success());
    // A new file took the original path.
    fs::create_dir_all(a.parent().unwrap()).unwrap();
    fs::write(&a, b"newcomer").unwrap();

    let out = fx.cmd(&["undo"]);
    assert!(!out.status.success(), "undo should report failure on conflict");
    let text = stdout(&out);
    assert!(text.contains("conflict"), "got: {text}");
    assert_eq!(fs::read(&a).unwrap(), b"newcomer", "undo must not overwrite");
    // Entry stays in the trash.
    assert!(stdout(&fx.cmd(&["trash", "list"])).contains("1 entries"));
}

#[test]
fn protected_dirs_and_in_use_are_excluded() {
    let fx = Fixture::new("exclude");
    // Protect <root>/keep: config gets an extra protected_dirs entry.
    let keep = fx.root.join("keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(&fx.config, format!(
        "clean_roots = [\"{}\"]\nprotected_dirs = [\"{}\"]\n",
        toml_path(&fx.root),
        toml_path(&keep)
    ))
    .unwrap();

    fx.file("keep/precious.txt", b"p", 1_600_000_000);
    let busy = fx.file("app/busy.log", b"busy", 1_600_000_000);

    // Hold `busy` open in THIS process; the child scan reads /proc and must exclude it.
    let _handle = fs::File::open(&busy).unwrap();

    let out = fx.cmd(&["scan", "--explain"]);
    let text = stdout(&out);
    // /proc 探测仅 Linux（mac/win 上 in-use 规则是文档化 no-op）：
    // Linux 下 busy.log 被排除 → 0 候选；其余平台 busy.log 是普通候选。
    if cfg!(target_os = "linux") {
        assert!(text.contains("0 candidates"), "got: {text}");
        assert!(text.contains("in use"), "got: {text}");
    } else {
        assert!(text.contains("1 candidates"), "got: {text}");
    }
    assert!(text.contains("protected dir"), "got: {text}");

    // clean：Linux 什么都不动（唯一候选 in-use）；其余平台 busy.log 正常清理。
    if !cfg!(target_os = "linux") {
        drop(_handle); // 别让父进程句柄干扰子进程移动文件
    }
    let out = fx.cmd(&["clean", "--yes"]);
    let text = stdout(&out);
    if cfg!(target_os = "linux") {
        assert!(text.contains("Nothing to clean."), "got: {text}");
    } else {
        assert!(text.contains("moved 1 file(s)"), "got: {text}");
    }
    assert!(keep.join("precious.txt").exists());
    assert_eq!(busy.exists(), cfg!(target_os = "linux"));
}

#[test]
fn dry_run_moves_nothing() {
    let fx = Fixture::new("dry");
    let a = fx.file("app/a.log", b"aaa", 1_600_000_000);
    let out = fx.cmd(&["clean", "--dry-run"]);
    assert!(stdout(&out).contains("dry run"));
    assert!(a.exists());
    assert!(stdout(&fx.cmd(&["trash", "list"])).contains("empty"));
}

#[test]
fn depth_flag_limits_scan() {
    let fx = Fixture::new("depth");
    let top = fx.file("top.txt", b"t", 1_600_000_000);
    let deep = fx.file("sub/deep/low.txt", b"l", 1_600_000_000);

    let out = fx.cmd(&["scan", "--depth", "1"]);
    let text = stdout(&out);
    assert!(text.contains("top.txt") && !text.contains("low.txt"), "got: {text}");

    // --depth applies to clean too.
    let out = fx.cmd(&["clean", "--yes", "--depth", "1"]);
    assert!(stdout(&out).contains("moved 1 file(s)"), "got: {}", stdout(&out));
    assert!(!top.exists());
    assert!(deep.exists());
}

#[test]
fn purge_empties_trash() {
    let fx = Fixture::new("purge");
    fx.file("app/a.log", b"aaa", 1_600_000_000);
    assert!(fx.cmd(&["clean", "--yes"]).status.success());
    let out = fx.cmd(&["trash", "purge", "--yes"]);
    assert!(stdout(&out).contains("purged 1 entries"));
    let _: &Path = Path::new("");
}

mod config;
mod inuse;
mod scan;
mod trash;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};

use config::Config;
use scan::{human_age, human_size, Scanner};
use trash::Trash;

#[derive(Parser)]
#[command(name = "just-clean", about = "Rule-based reversible file cleanup (P0)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List cleanup candidates (files passing all deterministic rules).
    Scan {
        /// Directories to scan; defaults to `clean_roots` from config.
        paths: Vec<PathBuf>,
        /// Also show excluded files grouped by rule.
        #[arg(long)]
        explain: bool,
        /// Max directory layers below each root (1 = direct children only).
        #[arg(short, long)]
        depth: Option<usize>,
    },
    /// Move selected candidates to the trash (interactive by default).
    Clean {
        paths: Vec<PathBuf>,
        /// Skip selection and confirmation; take everything.
        #[arg(short, long)]
        yes: bool,
        /// Show what would be moved without moving (selects all, no prompt).
        #[arg(long)]
        dry_run: bool,
        /// Max directory layers below each root (1 = direct children only).
        #[arg(short, long)]
        depth: Option<usize>,
    },
    /// Restore trashed files (most recent session by default).
    Undo {
        /// Restore a specific session id instead of the latest.
        #[arg(long)]
        session: Option<String>,
        /// Restore everything in the trash.
        #[arg(long)]
        all: bool,
    },
    #[command(subcommand)]
    Trash(TrashCmd),
}

#[derive(Subcommand)]
enum TrashCmd {
    /// List trashed files.
    List,
    /// Permanently delete everything in the trash.
    Purge {
        #[arg(short, long)]
        yes: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let cfg = Config::load()?;
    match cli.cmd {
        Cmd::Scan { paths, explain, depth } => {
            cmd_scan(&cfg, &paths, explain, depth)?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Clean { paths, yes, dry_run, depth } => cmd_clean(&cfg, &paths, yes, dry_run, depth),
        Cmd::Undo { session, all } => cmd_undo(session, all),
        Cmd::Trash(sub) => {
            cmd_trash(sub)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Gather scan inputs shared by `scan` and `clean`.
fn prepare(cfg: &Config, cli_paths: &[PathBuf], depth: Option<usize>) -> Result<(Trash, scan::ScanOutcome)> {
    let trash = Trash::open()?;
    let roots: Vec<PathBuf> = if cli_paths.is_empty() {
        cfg.clean_roots.clone()
    } else {
        cli_paths.to_vec()
    };
    if roots.is_empty() {
        bail!("no clean roots configured and no paths given");
    }
    let in_use = inuse::collect_in_use_paths();
    let scanner = Scanner::new(cfg, &in_use, trash.dir().to_path_buf()).with_depth(depth);
    let outcome = scanner.scan(&roots);
    Ok((trash, outcome))
}

fn cmd_scan(cfg: &Config, paths: &[PathBuf], explain: bool, depth: Option<usize>) -> Result<()> {
    let (trash, outcome) = prepare(cfg, paths, depth)?;
    print_candidates(&outcome);
    if explain {
        print_exclusions(&outcome);
    }
    println!("trash: {}", trash.dir().display());
    Ok(())
}

fn print_candidates(outcome: &scan::ScanOutcome) {
    let mut total = 0u64;
    let mut count = 0usize;
    for (i, item) in outcome.candidates().enumerate() {
        println!(
            "{:>4}  {:>9}  {:>5}  {}",
            i + 1,
            human_size(item.size),
            human_age(item.mtime),
            item.path.display()
        );
        total += item.size;
        count += 1;
    }
    for (root, exc) in &outcome.skipped_roots {
        println!("skipped root {}: {}", root.display(), exc.label());
    }
    println!("\n{count} candidates, {} total.", human_size(total));
}

fn print_exclusions(outcome: &scan::ScanOutcome) {
    use std::collections::BTreeMap;
    let mut by_label: BTreeMap<&str, usize> = BTreeMap::new();
    for item in outcome.items.iter().filter(|i| !i.is_candidate()) {
        if let Some(exc) = &item.excluded {
            *by_label.entry(exc.label()).or_default() += 1;
        }
    }
    println!("\nExcluded:");
    for (dir, exc) in &outcome.skipped_dirs {
        println!("  subtree {} ({})", dir.display(), exc.label());
    }
    if by_label.is_empty() && outcome.skipped_dirs.is_empty() {
        println!("  (none)");
    }
    for (label, n) in by_label {
        println!("  {n:>5}  {label}");
    }
}

fn cmd_clean(cfg: &Config, paths: &[PathBuf], yes: bool, dry_run: bool, depth: Option<usize>) -> Result<ExitCode> {
    let (trash, outcome) = prepare(cfg, paths, depth)?;
    let candidates: Vec<_> = outcome.candidates().cloned().collect();
    if candidates.is_empty() {
        println!("Nothing to clean.");
        return Ok(ExitCode::SUCCESS);
    }
    print_candidates(&outcome);

    let selected: Vec<usize> = if yes || dry_run {
        (1..=candidates.len()).collect()
    } else {
        loop {
            print!("\nSelect [all|none|1,3-5] (default all): ");
            io::stdout().flush()?;
            let mut line = String::new();
            let n = io::stdin().read_line(&mut line)?;
            if n == 0 {
                // EOF (non-interactive stdin): do nothing rather than assume.
                println!("no input (stdin closed); nothing selected. Use --yes to automate.");
                return Ok(ExitCode::SUCCESS);
            }
            match parse_selection(line.trim(), candidates.len()) {
                Ok(Some(idx)) => break idx,
                Ok(None) => {
                    println!("nothing selected.");
                    return Ok(ExitCode::SUCCESS);
                }
                Err(msg) => println!("invalid selection: {msg}"),
            }
        }
    };
    if selected.is_empty() {
        println!("nothing selected.");
        return Ok(ExitCode::SUCCESS);
    }

    let mut total = 0u64;
    for &i in &selected {
        total += candidates[i - 1].size;
    }
    if dry_run {
        println!("dry run: would move {} files ({}) to trash.", selected.len(), human_size(total));
        return Ok(ExitCode::SUCCESS);
    }

    let session = new_session_id();
    let mut moved = 0usize;
    let mut failed = 0usize;
    for &i in &selected {
        match trash.move_in(&candidates[i - 1].path, &session) {
            Ok(_) => moved += 1,
            Err(e) => {
                eprintln!("failed to trash {}: {e:#}", candidates[i - 1].path.display());
                failed += 1;
            }
        }
    }
    println!("moved {moved} file(s) ({}), session {session}. Undo with: just-clean undo", human_size(total));
    if failed > 0 {
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn cmd_undo(session: Option<String>, all: bool) -> Result<ExitCode> {
    let trash = Trash::open()?;
    let sessions: Vec<String> = if all {
        let mut s: Vec<String> = trash
            .list()?
            .into_iter()
            .map(|e| e.session)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        s.sort();
        s
    } else {
        match session {
            Some(s) => vec![s],
            None => match trash.latest_session()? {
                Some(s) => vec![s],
                None => {
                    println!("trash is empty.");
                    return Ok(ExitCode::SUCCESS);
                }
            },
        }
    };
    let mut conflicts = Vec::new();
    let mut restored = 0usize;
    for s in sessions.iter().rev() {
        let (r, c) = trash.restore_session(s)?;
        restored += r;
        conflicts.extend(c);
    }
    println!("restored {restored} file(s).");
    for entry in &conflicts {
        println!("conflict: {} already exists, kept in trash", entry.original.display());
    }
    if conflicts.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

fn cmd_trash(sub: TrashCmd) -> Result<()> {
    let trash = Trash::open()?;
    match sub {
        TrashCmd::List => {
            let entries = trash.list()?;
            if entries.is_empty() {
                println!("trash is empty ({}).", trash.dir().display());
                return Ok(());
            }
            let mut total = 0u64;
            for e in &entries {
                println!("{}  {:>9}  {}  <- {}", e.id, human_size(e.size), e.session, e.original.display());
                total += e.size;
            }
            println!("\n{} entries, {} total. trash: {}", entries.len(), human_size(total), trash.dir().display());
        }
        TrashCmd::Purge { yes } => {
            let n = trash.list()?.len();
            if n == 0 {
                println!("trash is empty.");
                return Ok(());
            }
            if !yes {
                print!("permanently delete {n} entries? [y/N] ");
                io::stdout().flush()?;
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                if !matches!(line.trim().to_lowercase().as_str(), "y" | "yes") {
                    println!("aborted.");
                    return Ok(());
                }
            }
            let n = trash.purge()?;
            println!("purged {n} entries.");
        }
    }
    Ok(())
}

/// Parse `1,3-5,7` into 1-based indices; `""`/`all` → everything, `none`/`q` → None.
fn parse_selection(input: &str, len: usize) -> Result<Option<Vec<usize>>, String> {
    if input.is_empty() || input == "all" || input == "a" {
        return Ok(Some((1..=len).collect()));
    }
    if input == "none" || input == "q" {
        return Ok(None);
    }
    let mut out = Vec::new();
    for token in input.split(',') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((a, b)) = token.split_once('-') {
            let a: usize = a.trim().parse().map_err(|_| format!("bad range '{token}'"))?;
            let b: usize = b.trim().parse().map_err(|_| format!("bad range '{token}'"))?;
            if a == 0 || b > len || a > b {
                return Err(format!("range '{token}' out of bounds (1..={len})"));
            }
            out.extend(a..=b);
        } else {
            let n: usize = token.parse().map_err(|_| format!("bad number '{token}'"))?;
            if n == 0 || n > len {
                return Err(format!("index {n} out of bounds (1..={len})"));
            }
            out.push(n);
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(Some(out))
}

fn new_session_id() -> String {
    let secs = scan::to_unix(std::time::SystemTime::now());
    format!("{secs}-{}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::parse_selection;

    #[test]
    fn selection_parsing() {
        assert_eq!(parse_selection("", 3).unwrap().unwrap(), vec![1, 2, 3]);
        assert_eq!(parse_selection("all", 3).unwrap().unwrap(), vec![1, 2, 3]);
        assert_eq!(parse_selection("none", 3).unwrap(), None);
        assert_eq!(parse_selection("2", 5).unwrap().unwrap(), vec![2]);
        assert_eq!(parse_selection("1-3", 5).unwrap().unwrap(), vec![1, 2, 3]);
        assert_eq!(parse_selection("3,1,2-2", 5).unwrap().unwrap(), vec![1, 2, 3]);
        assert!(parse_selection("0", 3).is_err());
        assert!(parse_selection("4", 3).is_err());
        assert!(parse_selection("1-4", 3).is_err());
        assert!(parse_selection("x", 3).is_err());
    }
}

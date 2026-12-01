use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// User-facing configuration. All paths are expanded (`~` handled) at load time.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Roots that are considered cleanable by default (no explicit CLI paths given).
    pub clean_roots: Vec<PathBuf>,
    /// Absolute prefixes that are never candidates, even inside a clean root.
    pub protected_dirs: Vec<PathBuf>,
    /// Files smaller than this are not candidates.
    pub min_size_bytes: u64,
    /// Files modified more recently than this many days are not candidates.
    pub min_age_days: u64,
    /// Whether dot-files are candidates (dot-directories are always descended).
    pub include_hidden: bool,
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self {
            clean_roots: default_clean_roots(),
            protected_dirs: default_protected_dirs(&home),
            min_size_bytes: 0,
            min_age_days: 0,
            include_hidden: true,
        }
    }
}

fn default_clean_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(cache) = dirs::cache_dir() {
        roots.push(cache);
    }
    roots
}

fn default_protected_dirs(home: &PathBuf) -> Vec<PathBuf> {
    vec![
        // System prefixes.
        PathBuf::from("/usr"),
        PathBuf::from("/etc"),
        PathBuf::from("/bin"),
        PathBuf::from("/sbin"),
        PathBuf::from("/lib"),
        PathBuf::from("/lib64"),
        PathBuf::from("/boot"),
        PathBuf::from("/sys"),
        PathBuf::from("/proc"),
        PathBuf::from("/dev"),
        PathBuf::from("/run"),
        // User document directories.
        home.join("Documents"),
        home.join("Desktop"),
        home.join("Downloads"),
        home.join("Pictures"),
        home.join("Music"),
        home.join("Videos"),
    ]
}

impl Config {
    /// Load config. Precedence: `$JUST_CLEAN_CONFIG` file, then
    /// `<config_dir>/just-clean/config.toml`, then defaults. Missing file = defaults.
    pub fn load() -> Result<Self> {
        let path = std::env::var_os("JUST_CLEAN_CONFIG")
            .map(PathBuf::from)
            .or_else(|| dirs::config_dir().map(|d| d.join("just-clean").join("config.toml")));
        let Some(path) = path else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let cfg: Config =
                    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
                Ok(cfg.expand_tilde())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// Expand a leading `~` in every path to the user's home directory.
    fn expand_tilde(mut self) -> Self {
        let home = dirs::home_dir();
        let expand = |p: &PathBuf| -> PathBuf {
            let s = p.to_string_lossy();
            if s == "~" {
                home.clone().unwrap_or_else(|| p.clone())
            } else if let Some(rest) = s.strip_prefix("~/") {
                home.clone()
                    .unwrap_or_else(|| p.clone())
                    .join(rest)
            } else {
                p.clone()
            }
        };
        self.clean_roots = self.clean_roots.iter().map(expand).collect();
        self.protected_dirs = self.protected_dirs.iter().map(expand).collect();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_toml_with_defaults() {
        let cfg: Config = toml::from_str("min_age_days = 30").unwrap();
        assert_eq!(cfg.min_age_days, 30);
        assert_eq!(cfg.min_size_bytes, 0);
        assert!(cfg.include_hidden);
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(toml::from_str::<Config>("unknown_key = 1").is_err());
    }

    #[test]
    fn expands_tilde() {
        let cfg = Config {
            clean_roots: vec![PathBuf::from("~/cache")],
            ..Default::default()
        }
        .expand_tilde();
        let home = dirs::home_dir().unwrap();
        assert_eq!(cfg.clean_roots[0], home.join("cache"));
    }
}

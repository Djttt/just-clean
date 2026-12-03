//! 文件哈希与重复分组 (Claude.md §3.5, §6.2, Sprint 2)。
//!
//! 分层策略：大小预筛选在 SQL 侧完成（database::analysis_store），
//! 这里负责流式 SHA-256 与纯函数分组，便于脱离数据库单测。
//! 注意 Claude.md §3.5：哈希只识别相同内容，不代表可以删除。

use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

/// 哈希算法名（file_hashes.algorithm 取值）。
pub const ALGORITHM: &str = "sha256";
/// 流式读取缓冲：大文件不整读进内存（§3.5「大文件哈希采用流式读取」）。
const READ_BUF: usize = 256 * 1024;

/// 流式计算文件 SHA-256，返回小写 hex。
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; READ_BUF];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// 已通过大小预筛选并完成哈希的文件（哈希相同即内容相同的候选）。
#[derive(Debug, Clone)]
pub struct HashedEntry {
    /// file_entries.id。
    pub entry_id: String,
    pub path: String,
    pub size_bytes: i64,
    pub modified_at: Option<i64>,
    pub hash: String,
}

/// 一组内容完全相同的文件（≥2 个成员）。
#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub hash: String,
    pub file_size: i64,
    pub members: Vec<HashedEntry>,
    /// 推荐保留的成员下标（members 之内），其余为可清理副本。
    pub keep_index: usize,
}

impl DuplicateGroup {
    /// 可回收空间 = size × (n - 1)。
    pub fn wasted_bytes(&self) -> i64 {
        self.file_size * (self.members.len() - 1) as i64
    }
}

/// 按哈希分组，只保留成员数 ≥2 的组；组内与组间均确定性排序，
/// 保证重复扫描得到稳定结果。
///
/// 保留建议（F04：用户最终自选，这里只是默认推荐）：
/// 路径最短者胜出（更可能是“本体”而非深层副本），
/// 同长度按字典序；排序后的原顺序在组内按路径字典序稳定排列。
pub fn group_duplicates(entries: Vec<HashedEntry>) -> Vec<DuplicateGroup> {
    let mut by_hash: std::collections::BTreeMap<String, Vec<HashedEntry>> = Default::default();
    for e in entries {
        by_hash.entry(e.hash.clone()).or_default().push(e);
    }

    by_hash
        .into_values()
        .filter(|ms| ms.len() > 1)
        .map(|mut members| {
            members.sort_by(|a, b| a.path.cmp(&b.path));
            let keep_index = members
                .iter()
                .enumerate()
                .min_by_key(|(_, m)| {
                    (
                        m.path.chars().filter(|c| *c == '/' || *c == '\\').count(),
                        m.path.as_str(),
                    )
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            let file_size = members.first().map(|m| m.size_bytes).unwrap_or(0);
            let hash = members.first().map(|m| m.hash.clone()).unwrap_or_default();
            DuplicateGroup {
                hash,
                file_size,
                members,
                keep_index,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("jc-dup-{tag}-{}", std::process::id()))
    }

    fn entry(entry_id: &str, path: &str, size: i64, hash: &str) -> HashedEntry {
        HashedEntry {
            entry_id: entry_id.into(),
            path: path.into(),
            size_bytes: size,
            modified_at: Some(1_700_000_000_000),
            hash: hash.into(),
        }
    }

    #[test]
    fn sha256_matches_known_vectors() {
        let p = temp_path("hash");
        fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        // 空文件。
        fs::write(&p, b"").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        // 跨缓冲边界的大文件：256 KiB 缓冲 + 1 字节。
        let big = vec![b'z'; 256 * 1024 + 1];
        fs::write(&p, &big).unwrap();
        let expect = {
            use sha2::Digest;
            hex_lower(&Sha256::digest(&big))
        };
        assert_eq!(sha256_file(&p).unwrap(), expect);

        // 不存在的文件返回 Err 而非 panic。
        assert!(sha256_file(&temp_path("missing")).is_err());
        fs::remove_file(&p).unwrap();
    }

    #[test]
    fn groups_only_multi_member_hashes() {
        let groups = group_duplicates(vec![
            entry("1", "/a/x.dat", 100, "aa"),
            entry("2", "/b/x.dat", 100, "aa"),
            entry("3", "/c/only.dat", 50, "bb"), // 无重复候选
            entry("4", "/d/y.dat", 100, "cc"),
            entry("5", "/e/y.dat", 100, "cc"),
            entry("6", "/f/z.dat", 100, "dd"),
            entry("7", "/g/z.dat", 100, "dd"),
            entry("8", "/h/z.dat", 100, "dd"),
        ]);
        assert_eq!(groups.len(), 3);
        let g3 = groups.iter().find(|g| g.hash == "dd").unwrap();
        assert_eq!(g3.members.len(), 3);
        assert_eq!(g3.wasted_bytes(), 200, "3 副本浪费 2 份");
        // 组内按路径字典序。
        assert_eq!(
            g3.members
                .iter()
                .map(|m| m.path.as_str())
                .collect::<Vec<_>>(),
            vec!["/f/z.dat", "/g/z.dat", "/h/z.dat"]
        );
    }

    #[test]
    fn keep_prefers_shallowest_path() {
        let groups = group_duplicates(vec![
            entry("1", "/backup/old/deep/report.pptx", 10, "h"),
            entry("2", "/Users/dev/docs/report.pptx", 10, "h"),
            entry("3", "/tmp/report.pptx", 10, "h"),
        ]);
        assert_eq!(groups.len(), 1);
        let g = &groups[0];
        assert_eq!(
            g.members[g.keep_index].path, "/tmp/report.pptx",
            "路径最短者为保留候选"
        );
        assert_eq!(g.wasted_bytes(), 20, "3 个成员保留 1 个，浪费 2 份");
    }

    #[test]
    fn grouping_is_deterministic() {
        let mk = || {
            vec![
                entry("1", "/x/a", 5, "h1"),
                entry("2", "/x/b", 5, "h1"),
                entry("3", "/x/c", 7, "h2"),
                entry("4", "/x/d", 7, "h2"),
            ]
        };
        let g1 = group_duplicates(mk());
        let mut shuffled = mk();
        shuffled.reverse();
        let g2 = group_duplicates(shuffled);
        let ids = |gs: &Vec<DuplicateGroup>| {
            gs.iter()
                .map(|g| {
                    (
                        g.hash.clone(),
                        g.members
                            .iter()
                            .map(|m| m.entry_id.clone())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&g1), ids(&g2), "输入顺序不影响分组结果");
    }

    /// Sprint 7 性能基准：64 MiB 流式 SHA-256 吞吐。
    #[test]
    #[ignore = "性能基准：手动/发布前运行"]
    fn bench_sha256_64mb() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-dupbench-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("big.bin");
        {
            use std::io::Write;
            let mut fh = std::fs::File::create(&f).unwrap();
            let chunk = vec![7u8; 1024 * 1024];
            for _ in 0..64 {
                fh.write_all(&chunk).unwrap();
            }
        }
        let t = std::time::Instant::now();
        let hex = crate::sha256_file(&f).unwrap();
        let secs = t.elapsed().as_secs_f64();
        println!(
            "BENCH sha256: 64 MiB in {secs:.2}s ({:.0} MiB/s) hash={}…",
            64.0 / secs,
            &hex[..12]
        );
        assert!(secs < 120.0, "64 MiB 哈希超 120s，需调查");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

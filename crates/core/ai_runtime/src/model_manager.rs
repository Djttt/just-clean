//! 本地模型下载与版本管理（Claude.md §4.2「可选下载组件」、§7.6）。
//!
//! 布局：`<base>/<name>/<version>/<file>`；下载走注入的 `Fetcher`，
//! sha256 校验 + 原子 rename，杜绝半截文件冒充已下载。

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use thiserror::Error;

/// 内置默认模型清单（占位地址；正式发布前替换为真实发布源）。
pub const DEFAULT_MODEL: ModelManifest = ModelManifest {
    name: "file-classifier-mini",
    version: "v1",
    url: "https://models.arkenage.com/spacepilot/file-classifier-mini-v1.onnx",
    sha256_hex: "", // 空 = 下载时不校验（占位模型尚未发布）。
    file: "model.onnx",
};

#[derive(Debug, Clone)]
pub struct ModelManifest {
    pub name: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    /// 期望 sha256（hex 小写）；空串 = 跳过校验。
    pub sha256_hex: &'static str,
    pub file: &'static str,
}

impl ModelManifest {
    pub fn dir_in(&self, base: &Path) -> PathBuf {
        base.join(self.name).join(self.version)
    }
    pub fn path_in(&self, base: &Path) -> PathBuf {
        self.dir_in(base).join(self.file)
    }
}

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("下载失败: {0}")]
    Fetch(String),
    #[error("sha256 校验失败（期望 {expected}，实得 {actual}）")]
    Checksum { expected: String, actual: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// 下载器（注入式：生产 ureq，测试内存实现）。
pub trait Fetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// 真实下载器：ureq（rustls），跟随重定向。
pub struct UreqFetcher;

impl Fetcher for UreqFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
        use std::io::Read;
        let r = ureq::get(url).call().map_err(|e| format!("{e}"))?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status()));
        }
        let mut buf = Vec::new();
        r.into_body()
            .into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| format!("{e}"))?;
        Ok(buf)
    }
}

/// 模型状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelStatus {
    NotDownloaded,
    Ready { path: String, size_bytes: i64 },
    /// 文件在但哈希不符（或清单未给哈希则不会出现）。
    Corrupt { path: String },
}

/// 模型管理器（无状态工具集合，base = 模型根目录）。
pub struct ModelManager;

impl ModelManager {
    /// 默认根目录 `~/.spacepilot/models`。
    pub fn default_base_dir() -> PathBuf {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        home.join(".spacepilot").join("models")
    }

    pub fn status(base: &Path, m: &ModelManifest) -> ModelStatus {
        let path = m.path_in(base);
        let Ok(meta) = path.metadata() else {
            return ModelStatus::NotDownloaded;
        };
        if m.sha256_hex.is_empty() {
            return ModelStatus::Ready {
                path: path.to_string_lossy().into_owned(),
                size_bytes: meta.len() as i64,
            };
        }
        match sha256_file(&path) {
            Ok(hex) if hex == m.sha256_hex => ModelStatus::Ready {
                path: path.to_string_lossy().into_owned(),
                size_bytes: meta.len() as i64,
            },
            Ok(_) => ModelStatus::Corrupt {
                path: path.to_string_lossy().into_owned(),
            },
            Err(_) => ModelStatus::Corrupt {
                path: path.to_string_lossy().into_owned(),
            },
        }
    }

    /// 确保模型就绪：已存在（且哈希正确）直接返回，不重复下载。
    pub fn ensure(
        base: &Path,
        m: &ModelManifest,
        fetcher: &dyn Fetcher,
    ) -> Result<PathBuf, ModelError> {
        match Self::status(base, m) {
            ModelStatus::Ready { path, .. } => return Ok(PathBuf::from(path)),
            ModelStatus::Corrupt { .. } | ModelStatus::NotDownloaded => {}
        }
        let bytes = fetcher.fetch(m.url).map_err(ModelError::Fetch)?;
        if !m.sha256_hex.is_empty() {
            let actual = hex_sha256(&bytes);
            if actual != m.sha256_hex {
                return Err(ModelError::Checksum {
                    expected: m.sha256_hex.to_string(),
                    actual,
                });
            }
        }
        let dir = m.dir_in(base);
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("{}.part", m.file));
        fs::write(&tmp, &bytes)?;
        let target = m.path_in(base);
        fs::rename(&tmp, &target)?; // 原子落位
        Ok(target)
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sha256_file(path: &Path) -> Result<String, std::io::Error> {
    use std::io::Read;
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockFetcher {
        payload: Vec<u8>,
        fail: Option<String>,
        calls: std::cell::Cell<u32>,
    }

    impl Fetcher for MockFetcher {
        fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
            self.calls.set(self.calls.get() + 1);
            assert!(url.starts_with("https://"));
            match &self.fail {
                Some(e) => Err(e.clone()),
                None => Ok(self.payload.clone()),
            }
        }
    }

    fn manifest(sha: &'static str) -> ModelManifest {
        ModelManifest {
            name: "test-model",
            version: "v2",
            url: "https://example.com/model.bin",
            sha256_hex: sha,
            file: "model.bin",
        }
    }

    fn temp_base(tag: &str) -> PathBuf {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("jc-ai-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn download_verify_and_skip() {
        let base = temp_base("ensure");
        let payload = b"model-weights".to_vec();
        let sha = hex_sha256(&payload);
        let m = manifest(Box::leak(sha.into_boxed_str()));

        assert_eq!(ModelManager::status(&base, &m), ModelStatus::NotDownloaded);

        let f = MockFetcher {
            payload: payload.clone(),
            fail: None,
            calls: std::cell::Cell::new(0),
        };
        let path = ModelManager::ensure(&base, &m, &f).unwrap();
        assert_eq!(fs::read(&path).unwrap(), payload);
        assert_eq!(f.calls.get(), 1);

        // 已就绪 → 不再下载。
        let path2 = ModelManager::ensure(&base, &m, &f).unwrap();
        assert_eq!(path, path2);
        assert_eq!(f.calls.get(), 1);
        assert!(matches!(
            ModelManager::status(&base, &m),
            ModelStatus::Ready { .. }
        ));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn checksum_mismatch_and_corrupt_detect() {
        let base = temp_base("sha");
        let m = manifest("0000000000000000000000000000000000000000000000000000000000000000");
        let f = MockFetcher {
            payload: b"whatever".to_vec(),
            fail: None,
            calls: std::cell::Cell::new(0),
        };
        let err = ModelManager::ensure(&base, &m, &f).unwrap_err();
        assert!(matches!(err, ModelError::Checksum { .. }), "实得 {err:?}");
        // 校验失败不应留下正式文件。
        assert_eq!(ModelManager::status(&base, &m), ModelStatus::NotDownloaded);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn fetch_failure_propagates() {
        let base = temp_base("fail");
        let m = manifest("");
        let f = MockFetcher {
            payload: vec![],
            fail: Some("offline".into()),
            calls: std::cell::Cell::new(0),
        };
        assert!(matches!(
            ModelManager::ensure(&base, &m, &f),
            Err(ModelError::Fetch(_))
        ));
        let _ = fs::remove_dir_all(&base);
    }
}

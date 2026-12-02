//! 隐私过滤（Claude.md §4.4）：云端只拿最少元数据，默认不带文件名。

use std::path::Path;

use serde::{Deserialize, Serialize};

/// 允许出网的最小文件视图（永远不含文件内容与完整路径）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileMetadataView {
    /// scanner 分类（document/image/video/...）。
    pub file_type: String,
    pub size_bytes: i64,
    /// 规则命中类别或 "user_data"（§4.4 示例的 directory_category）。
    pub directory_category: String,
    /// 归一化扩展名（含点、小写）；无扩展名为空串。
    pub extension: String,
    pub modified_days_ago: Option<i64>,
}

/// 家目录 → `~`，并去掉文件名（路径只保留到目录层级）。
///
/// ```
/// # use ai_runtime::privacy::redact_path;
/// assert_eq!(
///     redact_path("/home/dj/Company/Project/secret/config.json", Some("/home/dj")),
///     "~/Company/Project/secret/",
/// );
/// ```
pub fn redact_path(path: &str, home: Option<&str>) -> String {
    let normalized = path.replace('\\', "/");
    let dir = match normalized.rfind('/') {
        Some(0) | None => "",
        Some(i) => &normalized[..i],
    };
    let mut dir = dir.to_string();
    if let Some(h) = home {
        let hn = h.replace('\\', "/").trim_end_matches('/').to_string();
        if !hn.is_empty() {
            if dir == hn {
                dir = "~".to_string();
            } else if let Some(rest) = dir.strip_prefix(&format!("{hn}/")) {
                dir = format!("~/{rest}");
            }
        }
    }
    if dir.is_empty() {
        return String::new();
    }
    if !dir.ends_with('/') {
        dir.push('/');
    }
    dir
}

/// 路径是否含常见敏感目录/关键字段（用于「是否值得带文件名」提示）。
pub fn is_sensitive_path(path: &str) -> bool {
    let p = path.to_lowercase();
    [
        "secret", "private", "credential", "password", "key", "token", "secret",
    ]
    .iter()
    .any(|k| p.contains(k))
}

/// 构造最小元数据视图。`directory_category` 取规则命中类别，否则 `user_data`。
#[allow(clippy::too_many_arguments)]
pub fn sanitize_file_metadata(
    path: &str,
    file_type: &str,
    extension: Option<&str>,
    size_bytes: i64,
    modified_at_ms: Option<i64>,
    now_ms: i64,
) -> FileMetadataView {
    let directory_category = match rules::evaluate_path(path) {
        Some(hit) => hit.category.to_string(),
        None => "user_data".to_string(),
    };
    let extension = match extension {
        Some(e) if !e.is_empty() => {
            let e = e.to_lowercase();
            if e.starts_with('.') {
                e
            } else {
                format!(".{e}")
            }
        }
        _ => String::new(),
    };
    let modified_days_ago = modified_at_ms
        .map(|m| ((now_ms - m).max(0)) / (24 * 3600 * 1000))
        .or_else(|| {
            // 没有修改时间元数据时退回文件系统 mtime（测试外可用）。
            Path::new(path).metadata().ok().and_then(|md| {
                md.modified()
                    .ok()
                    .map(|t| {
                        let ms = t
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as i64)
                            .unwrap_or(now_ms);
                        ((now_ms - ms).max(0)) / (24 * 3600 * 1000)
                    })
            })
        });
    FileMetadataView {
        file_type: file_type.to_string(),
        size_bytes,
        directory_category,
        extension,
        modified_days_ago,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_home_and_drop_filename() {
        assert_eq!(
            redact_path("/home/dj/Company/Project/secret_project/config.json", Some("/home/dj")),
            "~/Company/Project/secret_project/"
        );
        // 家目录本身。
        assert_eq!(redact_path("/home/dj/config.json", Some("/home/dj")), "~/");
        // 家目录外的路径原样保留目录层级。
        assert_eq!(redact_path("/var/log/app/x.log", None), "/var/log/app/");
        // Windows 风格也归一化。
        assert_eq!(
            redact_path("C:\\Users\\dj\\Downloads\\a.iso", Some("C:/Users/dj")),
            "~/Downloads/"
        );
    }

    #[test]
    fn cloud_view_matches_spec_example() {
        // Claude.md §4.4：.json + 104857600B + development_cache 类别。
        let v = sanitize_file_metadata(
            "/home/dj/dev/.cache/tool/config.json",
            "document",
            Some("JSON"),
            104857600,
            Some(1_700_000_000_000),
            1_700_000_000_000 + 120 * 24 * 3600 * 1000,
        );
        assert_eq!(v.extension, ".json");
        assert_eq!(v.size_bytes, 104857600);
        assert_eq!(v.modified_days_ago, Some(120));
        // .cache 命中缓存规则（rules::builtin_rules 的 application_cache）。
        assert_eq!(v.directory_category, "application_cache");
        // 视图里绝不出现路径或文件名。
        let json = serde_json::to_string(&v).unwrap();
        assert!(!json.contains("config.json"));
        assert!(!json.contains("/home/"));
    }

    #[test]
    fn unknown_dirs_are_user_data() {
        let v = sanitize_file_metadata("/data/photos/img.png", "image", Some("png"), 10, Some(0), 0);
        assert_eq!(v.directory_category, "user_data");
    }

    #[test]
    fn sensitive_detection() {
        assert!(is_sensitive_path("~/Vault/api_keys.txt"));
        assert!(!is_sensitive_path("~/Movies/trip.mp4"));
    }
}

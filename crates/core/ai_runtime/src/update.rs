//! 更新机制（Sprint 7 MVP）：GET 一个 JSON feed，比对语义化版本。
//!
//! Feed 形状：`{"version": "0.2.0", "notes": "…", "url": "https://…"}`。
//! 自动下载/安装属于系统能力（Squirrel/MSIX，Sprint 7 打包阶段），MVP
//! 先做「检查 + 展示 + 打开下载地址」；更新检查失败绝不影响核心功能。

use serde_json::Value;

/// 默认更新源（可在设置里用 `update.feed_url` 覆盖）。
pub const DEFAULT_FEED_URL: &str =
    "https://spacepilot.arkenage.com/releases/latest.json";

/// JSON GET 传输（注入式：生产 ureq / 测试 mock）。
pub trait Getter {
    fn get_json(&self, url: &str) -> Result<Value, String>;
}

/// 真实实现：ureq GET（rustls），非 2xx 报错。
pub struct UreqGetter;

impl Getter for UreqGetter {
    fn get_json(&self, url: &str) -> Result<Value, String> {
        use std::io::Read;
        let r = ureq::get(url).call().map_err(|e| format!("{e}"))?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status()));
        }
        let mut buf = String::new();
        r.into_body()
            .into_reader()
            .read_to_string(&mut buf)
            .map_err(|e| format!("{e}"))?;
        serde_json::from_str(&buf).map_err(|e| format!("更新源不是 JSON: {e}"))
    }
}

/// 检查结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
    pub notes: String,
    pub url: String,
}

/// 解析 `v?major.minor.patch`（多余的尾段/预发布后缀忽略）。
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let t = s.trim().trim_start_matches('v');
    let core = t.split(['-', '+']).next().unwrap_or("");
    let mut it = core.split('.');
    let (a, b, c) = (
        it.next()?.parse().ok()?,
        it.next().unwrap_or("0").parse::<u64>().unwrap_or(0),
        it.next().unwrap_or("0").parse::<u64>().unwrap_or(0),
    );
    Some((a, b, c))
}

/// latest 是否比 current 新（无法解析 → false，宁可提示「已是最新」也不催促）。
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// 检查更新（一次 GET）。feed 缺字段/坏 JSON 返回 Err，由 UI 温和展示。
pub fn check_update(
    feed_url: &str,
    current: &str,
    getter: &dyn Getter,
) -> Result<UpdateInfo, String> {
    let url = if feed_url.trim().is_empty() {
        DEFAULT_FEED_URL
    } else {
        feed_url.trim()
    };
    let v = getter.get_json(url)?;
    let latest = v
        .get("version")
        .and_then(|x| x.as_str())
        .ok_or("更新源缺少 version 字段")?
        .to_string();
    Ok(UpdateInfo {
        update_available: is_newer(&latest, current),
        current: current.to_string(),
        latest,
        notes: v
            .get("notes")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        url: v
            .get("url")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct MockGetter {
        body: Result<Value, String>,
        last: std::cell::RefCell<Option<String>>,
    }

    impl Getter for MockGetter {
        fn get_json(&self, url: &str) -> Result<Value, String> {
            *self.last.borrow_mut() = Some(url.to_string());
            match &self.body {
                Ok(v) => Ok(v.clone()),
                Err(e) => Err(e.clone()),
            }
        }
    }

    #[test]
    fn version_parsing_and_comparison() {
        assert_eq!(parse_version("0.1.0"), Some((0, 1, 0)));
        assert_eq!(parse_version("v1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("garbage"), None);
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("???", "0.1.0"), "坏版本不催促更新");
    }

    #[test]
    fn check_update_roundtrip() {
        let g = MockGetter {
            body: Ok(json!({"version": "0.9.0", "notes": "新签名", "url": "https://x/y"})),
            last: Default::default(),
        };
        let info = check_update("https://feed.example/latest.json", "0.1.0", &g).unwrap();
        assert!(info.update_available);
        assert_eq!(info.latest, "0.9.0");
        assert_eq!(info.notes, "新签名");
        assert_eq!(
            g.last.borrow().as_deref(),
            Some("https://feed.example/latest.json")
        );

        // 空 URL → 默认源。
        let _ = check_update("", "0.1.0", &g).unwrap();
        assert_eq!(g.last.borrow().as_deref(), Some(DEFAULT_FEED_URL));
    }

    #[test]
    fn check_update_errors() {
        let g = MockGetter { body: Err("offline".into()), last: Default::default() };
        assert!(check_update("https://x", "0.1.0", &g).is_err());

        let g2 = MockGetter {
            body: Ok(json!({"notes": "没有版本号"})),
            last: Default::default(),
        };
        let err = check_update("https://x", "0.1.0", &g2).unwrap_err();
        assert!(err.contains("version"), "实得 {err}");
    }
}

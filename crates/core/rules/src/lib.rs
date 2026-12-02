//! 安全规则与清理资格 (Claude.md §6.2, §8.1, Sprint 2「缓存规则系统」)。
//!
//! 规则引擎必须独立于 AI（Claude.md §12）：这里只有确定性的路径/扩展名
//! 匹配，输出风险等级和清理建议，不做任何文件系统写操作。
//! 等级语义（§8.1）：SAFE 可直接计划，LOW/MEDIUM 确认后清理，
//! HIGH/BLOCKED 默认禁止——内置缓存规则最高只给到 MEDIUM。

/// 风险等级（cleanup_candidates.risk_level / §8.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Safe,
    Low,
    Medium,
    High,
    Blocked,
}

impl RiskLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            RiskLevel::Safe => "safe",
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
            RiskLevel::Blocked => "blocked",
        }
    }
}

/// 路径匹配子句（同一规则内多个子句为 AND 关系）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matcher {
    /// 归一化路径包含该片段（如 `/library/caches/`，含首尾分隔符防误配）。
    PathContains(&'static str),
    /// 小写扩展名在列表内（不含点）。
    ExtIn(&'static [&'static str]),
}

/// 一条内置清理规则。id 会写入 cleanup_rules.id，保持稳定。
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub id: &'static str,
    pub name: &'static str,
    /// cleanup_candidates.category 取值。
    pub category: &'static str,
    pub risk: RiskLevel,
    /// 建议动作（cleanup_candidates.recommendation）。
    pub recommendation: &'static str,
    pub matchers: &'static [Matcher],
}

/// 归一化路径用于匹配：反斜杠 → `/`，全部小写。
/// 数据库仍保存原始平台路径，这里只服务规则匹配（Claude.md §5.4）。
pub fn normalize_path(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

/// 路径是否命中单条规则。`normalized` 须先过 [`normalize_path`]。
pub fn matches_rule(rule: &Rule, normalized: &str) -> bool {
    rule.matchers.iter().all(|m| match m {
        Matcher::PathContains(seg) => normalized.contains(seg),
        Matcher::ExtIn(exts) => exts
            .iter()
            .any(|e| normalized.len() > e.len() && normalized.ends_with(e)),
    })
}

/// 内置规则集（跨平台 MVP，顺序即优先级，首个命中生效）。
///
/// 保守原则：只覆盖可再生成的缓存/临时文件与明确可审阅的类别；
/// 不碰 Documents/Pictures 等用户数据（§F06「不允许通过文件名匹配就执行删除」，
/// 这里输出的也只是候选，最终由用户确认）。
pub fn builtin_rules() -> &'static [Rule] {
    &[
        Rule {
            id: "mac-user-library-caches",
            name: "macOS 用户缓存目录",
            category: "application_cache",
            risk: RiskLevel::Low,
            recommendation: "review_and_clean",
            matchers: &[Matcher::PathContains("/library/caches/")],
        },
        Rule {
            id: "dot-cache-dir",
            name: "应用缓存目录 (.cache)",
            category: "application_cache",
            risk: RiskLevel::Low,
            recommendation: "review_and_clean",
            matchers: &[Matcher::PathContains("/.cache/")],
        },
        Rule {
            id: "unix-tmp-dir",
            name: "系统临时目录 (/tmp)",
            category: "temp_file",
            risk: RiskLevel::Low,
            recommendation: "review_and_clean",
            matchers: &[Matcher::PathContains("/tmp/")],
        },
        Rule {
            id: "windows-user-temp",
            name: "Windows 用户临时目录",
            category: "temp_file",
            risk: RiskLevel::Low,
            recommendation: "review_and_clean",
            matchers: &[Matcher::PathContains("/appdata/local/temp/")],
        },
        Rule {
            id: "temp-extension",
            name: "临时/备份扩展名",
            category: "temp_file",
            risk: RiskLevel::Low,
            recommendation: "review_and_clean",
            matchers: &[Matcher::ExtIn(&["tmp", "temp", "bak"])],
        },
        Rule {
            id: "downloads-installers",
            name: "下载目录中的安装包",
            category: "installer",
            risk: RiskLevel::Medium,
            recommendation: "review",
            matchers: &[
                Matcher::PathContains("/downloads/"),
                Matcher::ExtIn(&["dmg", "pkg", "msi", "exe", "zip", "iso"]),
            ],
        },
        Rule {
            id: "node-modules",
            name: "Node.js 依赖目录",
            category: "dev_dependency",
            risk: RiskLevel::Medium,
            recommendation: "review",
            matchers: &[Matcher::PathContains("/node_modules/")],
        },
        Rule {
            id: "python-venv",
            name: "Python 虚拟环境",
            category: "dev_environment",
            risk: RiskLevel::Medium,
            recommendation: "review",
            matchers: &[Matcher::PathContains("/.venv/")],
        },
    ]
}

/// 命中结果：候选行的原料（不含文件身份，由调用方补充）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleHit {
    pub rule_id: &'static str,
    pub rule_name: &'static str,
    pub category: &'static str,
    pub risk_level: &'static str,
    pub recommendation: &'static str,
    pub reason: String,
}

/// 对一条原始路径求首个命中规则。
pub fn evaluate_path(path: &str) -> Option<RuleHit> {
    let normalized = normalize_path(path);
    builtin_rules().iter().find_map(|rule| {
        matches_rule(rule, &normalized).then(|| RuleHit {
            rule_id: rule.id,
            rule_name: rule.name,
            category: rule.category,
            risk_level: rule.risk.as_str(),
            recommendation: rule.recommendation,
            reason: format!("命中内置规则「{}」", rule.name),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(path: &str) -> Option<RuleHit> {
        evaluate_path(path)
    }

    #[test]
    fn mac_cache_dir_matches() {
        let h = hit("/Users/dev/Library/Caches/com.apple.Safari/WebKitCache/1.db").unwrap();
        assert_eq!(h.rule_id, "mac-user-library-caches");
        assert_eq!(h.category, "application_cache");
        assert_eq!(h.risk_level, "low");
        assert!(h.reason.contains("macOS 用户缓存目录"));
    }

    #[test]
    fn windows_paths_use_backslash_and_still_match() {
        let h = hit("C:\\Users\\dev\\AppData\\Local\\Temp\\a1b2\\install.log.tmp").unwrap();
        // Temp 目录规则排在扩展名规则之前，应命中目录规则。
        assert_eq!(h.rule_id, "windows-user-temp");
    }

    #[test]
    fn extension_only_rule() {
        let h = hit("/home/dev/projects/report.bak").unwrap();
        assert_eq!(h.rule_id, "temp-extension");
        assert_eq!(h.category, "temp_file");
    }

    #[test]
    fn installers_need_downloads_dir_and_known_extension() {
        let h = hit("/home/dev/Downloads/SpacePilot-1.0.dmg").unwrap();
        assert_eq!(h.rule_id, "downloads-installers");
        assert_eq!(h.risk_level, "medium");
        // 同扩展名但不在 Downloads：不命中任何规则。
        assert!(hit("/opt/tools/SpacePilot.dmg").is_none());
        // 无扩展名：完全不命中。
        assert!(hit("/home/dev/Downloads/License").is_none());
    }

    #[test]
    fn dev_dirs_match() {
        assert_eq!(
            hit("/home/dev/app/node_modules/vite/dist/index.mjs")
                .unwrap()
                .rule_id,
            "node-modules"
        );
        assert_eq!(
            hit("C:/work/proj/.venv/lib/site-packages/x.py")
                .unwrap()
                .rule_id,
            "python-venv"
        );
    }

    #[test]
    fn ordinary_files_do_not_match() {
        assert!(hit("/home/dev/Documents/notes.md").is_none());
        assert!(hit("/home/dev/Pictures/trip.jpg").is_none());
        // 「temp」作为普通词的一部分不应误命中扩展名规则。
        assert!(hit("/home/dev/Documents/temporary_plan.txt").is_none());
    }

    #[test]
    fn first_matching_rule_wins() {
        // 缓存目录里的 .tmp：目录规则（先声明）优先于扩展名规则。
        let h = hit("/home/dev/.cache/foo.tmp").unwrap();
        assert_eq!(h.rule_id, "dot-cache-dir");
    }

    #[test]
    fn rule_ids_unique_and_fields_nonempty() {
        let rules = builtin_rules();
        assert!(rules.len() >= 8);
        for (i, a) in rules.iter().enumerate() {
            assert!(!a.id.is_empty() && !a.category.is_empty());
            assert!(!a.recommendation.is_empty());
            assert!(!a.matchers.is_empty());
            for b in &rules[i + 1..] {
                assert_ne!(a.id, b.id);
            }
        }
    }

    #[test]
    fn normalized_paths_are_lowercase_forward_slash() {
        assert_eq!(normalize_path("C:\\Users\\A\\T.TXT"), "c:/users/a/t.txt");
        assert_eq!(normalize_path("/plain/Path"), "/plain/path");
    }
}

//! 启发式 L2 分类器：规则命中 → 目录模式 → 扩展名 → 兜底。
//! 纯本地、零依赖、断网可用；作为「本地 AI」层与云端降级兜底。

use crate::privacy::FileMetadataView;
use crate::schema::Verdict;

/// 本地启发式分类器。
pub struct HeuristicClassifier;

fn verdict(
    category: &str,
    risk: &str,
    recommendation: &str,
    explanation: String,
    confidence: f64,
) -> Verdict {
    Verdict {
        category: category.to_string(),
        risk_level: risk.to_string(),
        recommendation: recommendation.to_string(),
        explanation,
        confidence,
    }
}

impl HeuristicClassifier {
    /// 用路径 + 脱敏视图给出结论（`raw_path` 仅本地使用，绝不出网）。
    pub fn classify(raw_path: &str, meta: &FileMetadataView) -> Verdict {
        // 1) 内置规则引擎优先（与候选生成同一套规则，口径一致）。
        if let Some(hit) = rules::evaluate_path(raw_path) {
            return verdict(
                hit.category,
                hit.risk_level,
                hit.recommendation,
                format!("规则引擎命中「{}」：{}", hit.rule_name, hit.reason),
                0.9,
            );
        }

        let p = raw_path.replace('\\', "/").to_lowercase();

        // 2) 常见目录模式（规则表之外的开发目录）。
        if p.contains("/node_modules/") || p.ends_with("/node_modules") {
            return verdict(
                "dev_dependency",
                "low",
                "quarantine",
                "位于 node_modules 依赖目录，通常可由包管理器重新生成。".into(),
                0.75,
            );
        }
        if p.contains("/caches/") || p.contains("/cache/") {
            return verdict(
                "application_cache",
                "low",
                "quarantine",
                "位于缓存目录，应用可以自行重建。".into(),
                0.75,
            );
        }
        if p.contains("/downloads/") {
            return verdict(
                "user_data",
                "medium",
                "review",
                "位于下载目录，请确认是否还需要。".into(),
                0.6,
            );
        }

        // 3) 扩展名常识。
        let big = meta.size_bytes > 256 * 1024 * 1024;
        match meta.extension.as_str() {
            ".tmp" | ".temp" | ".log" | ".bak" | ".old" => {
                return verdict(
                    "temp_file",
                    "safe",
                    "quarantine",
                    "临时/备份类文件，一般可以安全移入隔离区。".into(),
                    0.8,
                )
            }
            ".dmg" | ".pkg" | ".exe" | ".msi" | ".iso" => {
                return verdict(
                    "installer",
                    "low",
                    "quarantine",
                    "安装包/镜像，安装完成后通常不再需要。".into(),
                    0.8,
                )
            }
            ".mp4" | ".mkv" | ".mov" if big => {
                return verdict(
                    "video",
                    "medium",
                    "review",
                    "大体积视频文件，删除前请确认内容还有保留价值。".into(),
                    0.55,
                )
            }
            ".onnx" | ".gguf" | ".safetensors" | ".bin" if big => {
                return verdict(
                    "model_file",
                    "medium",
                    "review",
                    "大模型权重文件，删除前请确认相关模型可以重新下载。".into(),
                    0.55,
                )
            }
            _ => {}
        }

        // 4) 兜底：用户数据，建议保留。
        verdict(
            "user_data",
            if big { "medium" } else { "low" },
            "keep",
            if big {
                "用途不明确的大文件，建议人工确认后再清理。".into()
            } else {
                "看起来是普通用户文件，建议保留。".into()
            },
            0.4,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::sanitize_file_metadata;

    fn meta(path: &str, ext: Option<&str>, size: i64) -> FileMetadataView {
        sanitize_file_metadata(path, "file", ext, size, Some(0), 0)
    }

    #[test]
    fn rule_hit_wins() {
        let path = "/home/dj/app/.cache/tool/blob.bin";
        let v = HeuristicClassifier::classify(path, &meta(path, Some("bin"), 100));
        assert_eq!(v.risk_level, "low");
        assert_eq!(v.category, "application_cache");
        assert!(v.confidence > 0.85);
        assert!(v.explanation.contains("规则引擎"));
    }

    #[test]
    fn node_modules_pattern() {
        let path = "/home/dj/proj/node_modules/left-pad/index.js";
        let v = HeuristicClassifier::classify(path, &meta(path, Some("js"), 1000));
        assert_eq!(v.category, "dev_dependency");
    }

    #[test]
    fn temp_extension() {
        let path = "/data/scratch/dump.tmp";
        let v = HeuristicClassifier::classify(path, &meta(path, Some("tmp"), 10));
        // 命中内置「临时/备份扩展名」规则（low + review_and_clean）。
        assert_eq!(v.risk_level, "low");
        assert_eq!(v.category, "temp_file");
    }

    #[test]
    fn big_model_file_is_medium() {
        let path = "/data/models/llm-7b.gguf";
        let v = HeuristicClassifier::classify(
            path,
            &meta(path, Some("gguf"), 300 * 1024 * 1024),
        );
        assert_eq!(v.risk_level, "medium");
        assert_eq!(v.category, "model_file");
    }

    #[test]
    fn fallback_is_keep() {
        let path = "/home/dj/documents/notes.md";
        let v = HeuristicClassifier::classify(path, &meta(path, Some("md"), 10));
        assert_eq!(v.recommendation, "keep");
        assert_eq!(v.category, "user_data");
    }
}

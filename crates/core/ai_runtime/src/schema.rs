//! AI 结果 Schema 校验（Claude.md §8「AI 原始输出限制长度并结构校验」）。
//! 本地启发式与两个云 provider 共用。

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_CATEGORY: usize = 40;
pub const MAX_RISK: usize = 12;
pub const MAX_RECOMMENDATION: usize = 200;
pub const MAX_EXPLANATION: usize = 500;

/// 校验通过的结论。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub category: String,
    pub risk_level: String,
    pub recommendation: String,
    pub explanation: String,
    pub confidence: f64,
}

#[derive(Debug, Error, PartialEq)]
pub enum VerdictError {
    #[error("输出不是 JSON 对象")]
    NotAnObject,
    #[error("字段 {0} 缺失或类型错误")]
    MissingField(&'static str),
    #[error("risk_level 非法: {0}")]
    BadRisk(String),
    #[error("字段 {field} 超长（{len} > {max}）")]
    TooLong {
        field: &'static str,
        len: usize,
        max: usize,
    },
}

/// 从可能包裹 ```json 围栏的文本里抠出 JSON 对象。
pub fn extract_json_object(text: &str) -> Option<serde_json::Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str(&text[start..=end]).ok()
}

fn str_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &'static str,
    max: usize,
) -> Result<String, VerdictError> {
    let v = obj
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or(VerdictError::MissingField(key))?;
    let len = v.chars().count();
    if len > max {
        return Err(VerdictError::TooLong {
            field: key,
            len,
            max,
        });
    }
    Ok(v.to_string())
}

/// 校验并归一化 verdict JSON。
pub fn validate_verdict(value: &serde_json::Value) -> Result<Verdict, VerdictError> {
    let obj = value.as_object().ok_or(VerdictError::NotAnObject)?;
    let category = str_field(obj, "category", MAX_CATEGORY)?;
    let risk = str_field(obj, "risk_level", MAX_RISK)?;
    if !matches!(risk.as_str(), "safe" | "low" | "medium" | "high" | "blocked") {
        return Err(VerdictError::BadRisk(risk));
    }
    let recommendation = str_field(obj, "recommendation", MAX_RECOMMENDATION)?;
    let explanation = str_field(obj, "explanation", MAX_EXPLANATION)?;
    let raw_conf = obj
        .get("confidence")
        .and_then(|v| v.as_f64())
        .ok_or(VerdictError::MissingField("confidence"))?;
    Ok(Verdict {
        category,
        risk_level: risk,
        recommendation,
        explanation,
        confidence: raw_conf.clamp(0.0, 1.0),
    })
}

/// 便捷入口：从字符串提取 + 校验。
pub fn parse_verdict(text: &str) -> Result<Verdict, VerdictError> {
    let value = extract_json_object(text).ok_or(VerdictError::NotAnObject)?;
    validate_verdict(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
    }

    const GOOD: &str = r#"{"category":"application_cache","risk_level":"low",
        "recommendation":"可安全移入隔离区","explanation":"这是应用缓存。","confidence":0.9}"#;

    #[test]
    fn valid_passes() {
        let v = parse_verdict(GOOD).unwrap();
        assert_eq!(v.risk_level, "low");
        assert!((v.confidence - 0.9).abs() < 1e-9);
    }

    #[test]
    fn markdown_fence_is_extracted() {
        let wrapped = format!("```json\n{GOOD}\n```");
        assert!(parse_verdict(&wrapped).is_ok());
    }

    #[test]
    fn bad_risk_rejected() {
        let j = json(r#"{"category":"c","risk_level":"ultra","recommendation":"r","explanation":"e","confidence":0.5}"#);
        assert_eq!(
            validate_verdict(&j),
            Err(VerdictError::BadRisk("ultra".into()))
        );
    }

    #[test]
    fn missing_and_wrong_type_fields() {
        let j = json(r#"{"category":"c","risk_level":"low","recommendation":"r","confidence":0.5}"#);
        assert_eq!(
            validate_verdict(&j),
            Err(VerdictError::MissingField("explanation"))
        );
        let j2 = json(r#"{"category":"c","risk_level":"low","recommendation":"r","explanation":"e","confidence":"0.5"}"#);
        assert_eq!(
            validate_verdict(&j2),
            Err(VerdictError::MissingField("confidence"))
        );
        assert_eq!(
            validate_verdict(&json("[1,2]")),
            Err(VerdictError::NotAnObject)
        );
    }

    #[test]
    fn overlong_explanation_rejected() {
        let long = "字".repeat(MAX_EXPLANATION + 1);
        let j = json(&format!(
            r#"{{"category":"c","risk_level":"low","recommendation":"r","explanation":"{long}","confidence":0.5}}"#
        ));
        assert!(matches!(
            validate_verdict(&j),
            Err(VerdictError::TooLong {
                field: "explanation",
                ..
            })
        ));
    }

    #[test]
    fn confidence_is_clamped() {
        let j = json(r#"{"category":"c","risk_level":"low","recommendation":"r","explanation":"e","confidence":1.7}"#);
        assert_eq!(validate_verdict(&j).unwrap().confidence, 1.0);
        let j2 = json(r#"{"category":"c","risk_level":"low","recommendation":"r","explanation":"e","confidence":-0.2}"#);
        assert_eq!(validate_verdict(&j2).unwrap().confidence, 0.0);
    }
}

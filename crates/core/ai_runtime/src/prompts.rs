//! Prompt 管理（Claude.md §7.6「Prompt 管理」）：带版本号的模板 + `{{var}}` 渲染。

use thiserror::Error;

use crate::privacy::FileMetadataView;

/// 模板集合版本。
pub const PROMPT_VERSION: &str = "v1";

/// 系统提示：约束「只建议、不删除 + 只输出 JSON」（§8 结构校验的前提）。
pub const SYSTEM_PROMPT_ZH: &str = "你是磁盘空间助手的文件分析引擎。你只能分析与建议，没有删除文件的权限。\
只输出一个 JSON 对象，不要输出其它文字。JSON 字段：\
category(字符串,≤40字), risk_level(safe|low|medium|high|blocked 之一), \
recommendation(字符串,≤200字,建议动作), explanation(字符串,≤500字,面向普通用户的中文解释), \
confidence(0.0~1.0 的小数)。";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PromptError {
    #[error("模板缺少变量: {0}")]
    MissingVariable(String),
}

/// 极简 `{{key}}` 渲染；缺变量直接报错（宁可失败，不发半截 prompt）。
pub fn render(template: &str, vars: &[(&str, &str)]) -> Result<String, PromptError> {
    let mut out = template.to_string();
    for (k, v) in vars {
        let token = format!("{{{{{k}}}}}");
        if !out.contains(&token) {
            return Err(PromptError::MissingVariable((*k).to_string()));
        }
        out = out.replace(&token, v);
    }
    // 剩余未替换的 {{...}} 说明模板与变量表不一致。
    if let Some(i) = out.find("{{") {
        let rest = &out[i..];
        let end = rest.find("}}").unwrap_or(rest.len());
        return Err(PromptError::MissingVariable(rest[2..end].to_string()));
    }
    Ok(out)
}

/// 文件分析用户 prompt（输入只有脱敏元数据 JSON，§4.4）。
pub fn file_analysis_prompt(meta: &FileMetadataView) -> String {
    let meta_json = serde_json::to_string(meta).unwrap_or_else(|_| "{}".into());
    format!(
        "请分析这个文件并给出清理建议。文件元数据（已脱敏，无文件名与完整路径）：\n{meta_json}"
    )
}

/// 磁盘摘要 prompt：输入是聚合统计，不是文件列表。
pub fn disk_summary_prompt(stats_json: &str, totals_json: &str) -> String {
    format!(
        "请针对这次磁盘扫描给出面向普通用户的中文空间摘要（一段话）与整理建议。\n\
         磁盘总体：{totals_json}\n分类统计：{stats_json}"
    )
}

/// Agent 对话 prompt：用户问题 + 本地上下文 + 可用工具说明。
pub fn agent_chat_prompt(question: &str, context_json: &str, tools_json: &str) -> String {
    format!(
        "用户问题：{question}\n本地扫描上下文：{context_json}\n\
         可用只读/建议工具：{tools_json}\n\
         只输出 JSON：{{\"text\": \"给用户的中文回答\", \
         \"tool\": {{\"name\": \"工具名或 null\", \"args\": {{}}}}}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_substitutes_all_vars() {
        let out = render("a={{a}} b={{b}}", &[("a", "1"), ("b", "2")]).unwrap();
        assert_eq!(out, "a=1 b=2");
    }

    #[test]
    fn render_missing_var_errors() {
        let err = render("a={{a}} b={{b}}", &[("a", "1")]).unwrap_err();
        assert_eq!(err, PromptError::MissingVariable("b".into()));
    }

    #[test]
    fn file_prompt_contains_only_meta() {
        let meta = FileMetadataView {
            file_type: "video".into(),
            size_bytes: 42,
            directory_category: "user_data".into(),
            extension: ".mp4".into(),
            modified_days_ago: Some(3),
        };
        let p = file_analysis_prompt(&meta);
        assert!(p.contains("\"size_bytes\":42"));
        assert!(p.contains("\"extension\":\".mp4\""));
        assert!(!p.contains('/'));
    }

    #[test]
    fn agent_prompt_is_json_contract() {
        let p = agent_chat_prompt("哪里最占空间？", "{}", "[]");
        assert!(p.contains("哪里最占空间？"));
        assert!(p.contains("{\"text\":"));
    }
}

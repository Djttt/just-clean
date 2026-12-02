//! 分析服务编排：脱敏 → 启发式兜底 →（启用且可用时）云端 LLM → 结构校验 →
//! ai_analyses 持久化。云端任何失败都降级到本地结论，不阻塞用户。

use rusqlite::{params, Connection};
use serde_json::json;
use thiserror::Error;

use database::ai_store::{self, AiAnalysisRow};

use crate::agent::{self, AgentCtx};
use crate::cloud::{ChatMessage, CloudClient, LlmTransport, ProviderKind, ProviderSettings};
use crate::heuristic::HeuristicClassifier;
use crate::privacy::sanitize_file_metadata;
use crate::prompts;
use crate::schema::Verdict;
use crate::types::AiAnalysis;

pub const SET_CLOUD_ENABLED: &str = "ai.cloud_enabled";
pub const SET_PROVIDER: &str = "ai.provider";
pub const SET_BASE_URL: &str = "ai.base_url";
pub const SET_MODEL: &str = "ai.model";
pub const SET_API_KEY: &str = "ai.api_key";

#[derive(Debug, Error)]
pub enum AiError {
    #[error("{0} 不存在")]
    NotFound(&'static str),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error("云端分析失败: {0}")]
    Cloud(String),
    #[error("AI 输出校验失败: {0}")]
    Schema(String),
}

fn setting(conn: &Connection, key: &str) -> String {
    database::settings_store::get_setting(conn, key)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// 云端是否启用（key 是否配置由具体调用再查）。
pub fn cloud_enabled(conn: &Connection) -> bool {
    matches!(
        setting(conn, SET_CLOUD_ENABLED).as_str(),
        "1" | "true" | "on" | "yes"
    )
}

/// 从 app_settings 载入云配置（缺省 Anthropic）。
pub fn load_provider_settings(conn: &Connection) -> ProviderSettings {
    let kind =
        ProviderKind::parse(&setting(conn, SET_PROVIDER)).unwrap_or(ProviderKind::Anthropic);
    let model = setting(conn, SET_MODEL);
    let default_model = match kind {
        ProviderKind::Anthropic => "claude-opus-5-5",
        ProviderKind::Openai => "gpt-4o-mini",
    };
    ProviderSettings {
        kind,
        base_url: setting(conn, SET_BASE_URL),
        api_key: setting(conn, SET_API_KEY),
        model: if model.is_empty() {
            default_model.to_string()
        } else {
            model
        },
    }
}

/// 云端可用 = 启用开关 + 有 key + 有 transport。
fn cloud_ready(settings: &ProviderSettings, transport: Option<&dyn LlmTransport>) -> bool {
    transport.is_some()
        && !settings.api_key.trim().is_empty()
}

/// 拉取云端结论；任何失败（网络/格式/校验）返回 None → 调用处降级。
fn cloud_verdict(
    settings: &ProviderSettings,
    transport: &dyn LlmTransport,
    user_prompt: &str,
    max_tokens: u32,
) -> Option<Verdict> {
    let client = CloudClient::new(transport);
    let msg = ChatMessage {
        system: Some(prompts::SYSTEM_PROMPT_ZH.to_string()),
        user: user_prompt.to_string(),
    };
    let text = client.complete(settings, &msg, max_tokens).ok()?;
    match crate::schema::parse_verdict(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!("AI 输出校验失败，降级本地启发式: {e}");
            None
        }
    }
}

/// 落库并转领域类型。
fn persist(
    conn: &Connection,
    target_type: &str,
    target_id: &str,
    provider: &str,
    model_name: Option<String>,
    verdict: &Verdict,
    input_json: Option<String>,
    now_ms: i64,
) -> Result<AiAnalysis, AiError> {
    let row = AiAnalysisRow {
        id: uuid::Uuid::new_v4().to_string(),
        target_type: target_type.to_string(),
        target_id: target_id.to_string(),
        provider: provider.to_string(),
        model_name,
        category: Some(verdict.category.clone()),
        risk_level: Some(verdict.risk_level.clone()),
        recommendation: Some(verdict.recommendation.clone()),
        explanation: Some(verdict.explanation.clone()),
        confidence: Some(verdict.confidence),
        input_metadata_json: input_json,
        result_json: Some(serde_json::to_string(verdict).unwrap_or_default()),
        created_at: now_ms,
    };
    ai_store::insert_analysis(conn, &row)?;
    Ok(AiAnalysis {
        id: row.id,
        target_type: row.target_type,
        target_id: row.target_id,
        provider: row.provider,
        model_name: row.model_name,
        category: row.category,
        risk_level: row.risk_level,
        recommendation: row.recommendation,
        explanation: row.explanation,
        confidence: row.confidence,
        created_at: row.created_at,
    })
}

fn provider_label(kind: ProviderKind, cloud_used: bool) -> String {
    if cloud_used {
        kind.as_str().to_string()
    } else {
        "local_heuristic".to_string()
    }
}

/// 分析单个文件（file_entries.id）。离线/未启用 → 启发式；云端失败 → 降级启发式。
pub fn analyze_file(
    conn: &Connection,
    file_id: &str,
    settings: &ProviderSettings,
    transport: Option<&dyn LlmTransport>,
    now_ms: i64,
) -> Result<AiAnalysis, AiError> {
    let found: Option<(String, Option<String>, String, i64, Option<i64>)> = conn
        .query_row(
            "SELECT path, extension, file_type, size_bytes, modified_at
             FROM file_entries WHERE id = ?1",
            params![file_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .ok();
    let (path, extension, file_type, size_bytes, modified_at) =
        found.ok_or(AiError::NotFound("文件"))?;

    let meta = sanitize_file_metadata(
        &path,
        &file_type,
        extension.as_deref(),
        size_bytes,
        modified_at,
        now_ms,
    );
    let local = HeuristicClassifier::classify(&path, &meta);

    let mut verdict = local.clone();
    let mut cloud_used = false;
    if cloud_ready(settings, transport) {
        if let Some(v) = cloud_verdict(
            settings,
            transport.unwrap(),
            &prompts::file_analysis_prompt(&meta),
            700,
        ) {
            verdict = v;
            cloud_used = true;
        }
    }

    let model = cloud_used.then(|| settings.model.clone());
    let input_json = Some(serde_json::to_string(&meta).unwrap_or_default());
    let provider = provider_label(settings.kind, cloud_used);
    let mut analysis = persist(
        conn,
        crate::types::TARGET_FILE,
        file_id,
        &provider,
        model,
        &verdict,
        input_json,
        now_ms,
    )?;
    if !cloud_used {
        analysis.explanation = analysis.explanation.map(|e| format!("{e}（本地分析）"));
    }
    Ok(analysis)
}

/// 磁盘摘要（target = 扫描任务）：聚合统计 → 启发式模板或云端。
pub fn disk_summary(
    conn: &Connection,
    task_id: &str,
    settings: &ProviderSettings,
    transport: Option<&dyn LlmTransport>,
    now_ms: i64,
) -> Result<AiAnalysis, AiError> {
    let files = database::scan_store::count_file_entries(conn, task_id)?;
    let stats = database::analysis_store::query_category_stats(conn, task_id)?;
    let total: i64 = stats.iter().map(|s| s.total_bytes).sum();

    let top = stats
        .iter()
        .max_by_key(|s| s.total_bytes)
        .map(|s| (s.file_type.clone(), s.total_bytes))
        .unwrap_or_else(|| ("file".to_string(), 0));
    let mut verdict = Verdict {
        category: "disk_overview".into(),
        risk_level: "low".into(),
        recommendation: "review".into(),
        explanation: format!(
            "共 {files} 个文件、约 {} 字节占用；最大占用类别是 {top:?}。\
             运行文件分析可以发现重复文件与清理候选。",
            human_bytes(total)
        ),
        confidence: 0.6,
    };
    let mut cloud_used = false;
    if cloud_ready(settings, transport) {
        let stats_json = serde_json::to_string(
            &stats
                .iter()
                .map(|s| {
                    json!({
                        "file_type": s.file_type,
                        "files": s.file_count,
                        "bytes": s.total_bytes,
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap_or_default();
        let totals_json = json!({ "files": files, "bytes": total }).to_string();
        if let Some(v) = cloud_verdict(
            settings,
            transport.unwrap(),
            &prompts::disk_summary_prompt(&stats_json, &totals_json),
            500,
        ) {
            verdict = v;
            cloud_used = true;
        }
    }

    let model = cloud_used.then(|| settings.model.clone());
    persist(
        conn,
        crate::types::TARGET_TASK,
        task_id,
        &provider_label(settings.kind, cloud_used),
        model,
        &verdict,
        Some(json!({ "files": files, "bytes": total }).to_string()),
        now_ms,
    )
}

fn human_bytes(b: i64) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

/// Agent 对话结果。
#[derive(Debug, Clone)]
pub struct AgentReply {
    pub text: String,
    pub plan_id: Option<String>,
}

/// 一次性工具往返的 Agent 对话（非流式 MVP）。
pub fn chat(
    conn: &Connection,
    task_id: &str,
    question: &str,
    settings: &ProviderSettings,
    transport: Option<&dyn LlmTransport>,
    now_ms: i64,
) -> Result<AgentReply, AiError> {
    if !cloud_ready(settings, transport) {
        return Ok(AgentReply {
            text: "云端 AI 未启用：基础扫描、分析与清理不依赖网络。在设置中开启并填写 API Key 后，\
可以用自然语言做复杂分析与生成清理计划。"
                .into(),
            plan_id: None,
        });
    }
    let files = database::scan_store::count_file_entries(conn, task_id)?;
    let context = json!({ "task_id": task_id, "files_indexed": files }).to_string();
    let tool_names: Vec<&str> = agent::tool_defs().iter().map(|t| t.name).collect();
    let prompt = prompts::agent_chat_prompt(
        question,
        &context,
        &serde_json::to_string(&tool_names).unwrap_or_default(),
    );
    let client = CloudClient::new(transport.unwrap());
    let msg = ChatMessage {
        system: Some(prompts::SYSTEM_PROMPT_ZH.to_string()),
        user: prompt,
    };
    let raw = client
        .complete(settings, &msg, 900)
        .map_err(|e| AiError::Cloud(e.to_string()))?;
    let value = crate::schema::extract_json_object(&raw)
        .ok_or_else(|| AiError::Schema("Agent 回复不是 JSON".into()))?;
    let text = value
        .get("text")
        .and_then(|t| t.as_str())
        .unwrap_or("（云端没有给出文字回答）")
        .to_string();
    let mut reply = AgentReply { text, plan_id: None };

    if let Some(tool) = value.get("tool").filter(|t| !t.is_null()) {
        let name = tool.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if !name.is_empty() && agent::is_registered(name) {
            let ctx = AgentCtx { conn, task_id, now_ms };
            let args = tool.get("args").cloned().unwrap_or(json!({}));
            match agent::dispatch_tool(&ctx, name, &args) {
                Ok(result) => {
                    if let Some(pid) = result.get("plan_id").and_then(|p| p.as_str()) {
                        reply.plan_id = Some(pid.to_string());
                    }
                    let brief: String = result
                        .to_string()
                        .chars()
                        .take(280)
                        .collect();
                    reply.text = format!("{}\n（工具 {} 结果：{brief}）", reply.text, name);
                }
                Err(e) => reply.text = format!("{}\n（工具 {name} 失败：{e}）", reply.text),
            }
        } else if !name.is_empty() {
            reply.text = format!("{}\n（{name} 不是允许的工具——AI 没有删除权限）", reply.text);
        }
    }
    Ok(reply)
}

/// 设置页「测试连接」。
pub fn test_cloud(
    settings: &ProviderSettings,
    transport: &dyn LlmTransport,
) -> Result<String, AiError> {
    let client = CloudClient::new(transport);
    let msg = ChatMessage::user_only("ping");
    let text = client
        .complete(settings, &msg, 16)
        .map_err(|e| AiError::Cloud(e.to_string()))?;
    Ok(text.chars().take(80).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockTransport {
        reply: String,
        fail: bool,
    }

    impl LlmTransport for MockTransport {
        fn post(
            &self,
            _url: &str,
            _headers: &[(&str, &str)],
            _body: &serde_json::Value,
        ) -> Result<serde_json::Value, String> {
            if self.fail {
                return Err("offline".into());
            }
            Ok(json!({
                "content": [{"type": "text", "text": self.reply}]
            }))
        }
    }

    fn db_with_file() -> (Connection, String) {
        let conn = database::open_in_memory().unwrap();
        database::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO scan_tasks (id, status, scan_type, created_at) VALUES ('t1', 'completed', 'manual', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_entries (id, scan_task_id, path, name, extension, file_type, size_bytes, is_directory, created_record_at)
             VALUES ('f1', 't1', '/home/dj/app/.cache/blob.bin', 'blob.bin', 'bin', 'file', 700, 0, 1)",
            [],
        )
        .unwrap();
        (conn, "t1".into())
    }

    fn settings(key: &str) -> ProviderSettings {
        ProviderSettings {
            kind: ProviderKind::Anthropic,
            base_url: String::new(),
            api_key: key.into(),
            model: "m".into(),
        }
    }

    const CLOUD_JSON: &str = r#"{"category":"application_cache","risk_level":"low","recommendation":"quarantine","explanation":"应用缓存文件，可移入隔离区。","confidence":0.88}"#;

    #[test]
    fn offline_falls_back_to_heuristic_and_persists() {
        let (conn, _t) = db_with_file();
        let s = settings(""); // 无 key
        let a = analyze_file(&conn, "f1", &s, None, 5).unwrap();
        assert_eq!(a.provider, "local_heuristic");
        assert_eq!(a.risk_level.as_deref(), Some("low"));
        // 已落库。
        let latest = ai_store::latest_analysis(&conn, "file", "f1").unwrap().unwrap();
        assert_eq!(latest.id, a.id);
        assert_eq!(latest.created_at, 5);
    }

    #[test]
    fn cloud_success_used_and_labeled() {
        let (conn, _t) = db_with_file();
        let t = MockTransport { reply: CLOUD_JSON.into(), fail: false };
        let a = analyze_file(&conn, "f1", &settings("k"), Some(&t), 9).unwrap();
        assert_eq!(a.provider, "anthropic");
        assert!((a.confidence.unwrap() - 0.88).abs() < 1e-9);
    }

    #[test]
    fn cloud_network_failure_degrades() {
        let (conn, _t) = db_with_file();
        let t = MockTransport { reply: String::new(), fail: true };
        let a = analyze_file(&conn, "f1", &settings("k"), Some(&t), 9).unwrap();
        assert_eq!(a.provider, "local_heuristic");
    }

    #[test]
    fn cloud_schema_violation_degrades() {
        let (conn, _t) = db_with_file();
        let t = MockTransport {
            reply: r#"{"category":"x","risk_level":"insane","recommendation":"r","explanation":"e","confidence":0.5}"#.into(),
            fail: false,
        };
        let a = analyze_file(&conn, "f1", &settings("k"), Some(&t), 9).unwrap();
        assert_eq!(a.provider, "local_heuristic");
    }

    #[test]
    fn disk_summary_offline_and_cloud() {
        let (conn, task) = db_with_file();
        let a = disk_summary(&conn, &task, &settings(""), None, 7).unwrap();
        assert_eq!(a.provider, "local_heuristic");
        assert!(a.explanation.unwrap().contains("共 1 个文件"));

        let t = MockTransport { reply: CLOUD_JSON.into(), fail: false };
        let b = disk_summary(&conn, &task, &settings("k"), Some(&t), 8).unwrap();
        assert_eq!(b.provider, "anthropic");
        assert_eq!(ai_store::recent_analyses(&conn, 10).unwrap().len(), 2);
    }

    #[test]
    fn chat_disabled_hint_and_tool_roundtrip() {
        let (conn, task) = db_with_file();
        let r = chat(&conn, &task, "哪里占空间？", &settings(""), None, 1).unwrap();
        assert!(r.text.contains("云端 AI 未启用"));

        let t = MockTransport {
            reply: json!({
                "text": "缓存目录占空间较多",
                "tool": {"name": "get_cache_candidates", "args": {}},
            })
            .to_string(),
            fail: false,
        };
        let r2 = chat(&conn, &task, "缓存多吗？", &settings("k"), Some(&t), 2).unwrap();
        assert!(r2.text.contains("get_cache_candidates"));

        // AI 提议删文件 → 不在注册表 → 提示无删除权。
        let t3 = MockTransport {
            reply: json!({"text": "删掉它", "tool": {"name": "delete_file", "args": {}}}).to_string(),
            fail: false,
        };
        let r3 = chat(&conn, &task, "删掉?", &settings("k"), Some(&t3), 3).unwrap();
        assert!(r3.text.contains("没有删除权限"));
        assert_eq!(r3.plan_id, None);
    }

    #[test]
    fn chat_create_plan_tool_sets_plan_id() {
        let (conn, task) = db_with_file();
        conn.execute(
            "INSERT INTO cleanup_candidates (id, scan_task_id, file_entry_id, category, risk_level, estimated_bytes, recommendation, created_at)
             VALUES ('c1', 't1', 'f1', 'application_cache', 'low', 700, 'review_and_clean', 1)",
            [],
        )
        .unwrap();
        let t = MockTransport {
            reply: json!({
                "text": "建议清理 1 项缓存",
                "tool": {"name": "create_cleanup_plan", "args": {"candidate_ids": ["c1"]}},
            })
            .to_string(),
            fail: false,
        };
        let r = chat(&conn, &task, "帮我规划", &settings("k"), Some(&t), 4).unwrap();
        assert!(r.plan_id.is_some());
    }
}

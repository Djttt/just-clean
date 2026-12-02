//! 云端 LLM 客户端：Anthropic Messages API 与 OpenAI 兼容 /chat/completions
//! 双协议（用户决策），共用 `LlmTransport` 注入（生产 ureq / 测试 mock）。
//! 非流式 MVP；输入只有脱敏 prompt，绝不带文件内容。

use serde_json::{json, Value};
use thiserror::Error;

/// 云端协议类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Anthropic,
    Openai,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Openai => "openai",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "anthropic" | "claude" => Some(ProviderKind::Anthropic),
            "openai" => Some(ProviderKind::Openai),
            _ => None,
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "https://api.anthropic.com",
            ProviderKind::Openai => "https://api.openai.com/v1",
        }
    }

    fn messages_url(self, base: &str) -> String {
        let base = base.trim_end_matches('/');
        match self {
            ProviderKind::Anthropic => format!("{base}/v1/messages"),
            ProviderKind::Openai => format!("{base}/chat/completions"),
        }
    }
}

/// 一次对话请求（system 可空）。
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub system: Option<String>,
    pub user: String,
}

impl ChatMessage {
    pub fn user_only(user: impl Into<String>) -> Self {
        ChatMessage { system: None, user: user.into() }
    }
}

/// 云配置（来自 app_settings；api_key 只在本模块使用，不回传 UI 列表）。
#[derive(Debug, Clone)]
pub struct ProviderSettings {
    pub kind: ProviderKind,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl ProviderSettings {
    /// base_url 为空时回落到协议默认端点。
    pub fn effective_base_url(&self) -> String {
        if self.base_url.trim().is_empty() {
            self.kind.default_base_url().to_string()
        } else {
            self.base_url.clone()
        }
    }
}

#[derive(Debug, Error)]
pub enum CloudError {
    #[error("HTTP 传输失败: {0}")]
    Transport(String),
    #[error("响应格式不符合预期: {0}")]
    BadResponse(String),
    #[error("未配置 API Key")]
    MissingApiKey,
}

/// JSON POST 传输层（注入式）。
pub trait LlmTransport {
    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, String>;
}

/// 真实传输：ureq（rustls），阻塞调用（外层 spawn_blocking）。
pub struct UreqTransport;

impl LlmTransport for UreqTransport {
    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, String> {
        use std::io::Read;
        let mut req = ureq::post(url);
        for (k, v) in headers {
            req = req.header(k.to_string(), v.to_string());
        }
        let payload = body.to_string();
        let r = req.send(payload.as_bytes()).map_err(|e| format!("{e}"))?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status()));
        }
        let mut buf = String::new();
        r.into_body()
            .into_reader()
            .read_to_string(&mut buf)
            .map_err(|e| format!("{e}"))?;
        serde_json::from_str(&buf).map_err(|e| format!("响应不是 JSON: {e}"))
    }
}

/// 组装请求体（协议差异都收在这里，便于单测）。
pub fn build_request_body(kind: ProviderKind, settings: &ProviderSettings, msg: &ChatMessage, max_tokens: u32) -> Value {
    match kind {
        ProviderKind::Anthropic => {
            let mut body = json!({
                "model": settings.model,
                "max_tokens": max_tokens,
                "messages": [{ "role": "user", "content": msg.user }],
            });
            if let Some(sys) = &msg.system {
                body["system"] = json!(sys);
            }
            body
        }
        ProviderKind::Openai => {
            let mut messages = Vec::new();
            if let Some(sys) = &msg.system {
                messages.push(json!({ "role": "system", "content": sys }));
            }
            messages.push(json!({ "role": "user", "content": msg.user }));
            json!({ "model": settings.model, "max_tokens": max_tokens, "messages": messages })
        }
    }
}

/// 请求头（Anthropic 用 x-api-key + anthropic-version；OpenAI 用 Bearer）。
pub fn build_headers(kind: ProviderKind, settings: &ProviderSettings) -> Vec<(String, String)> {
    match kind {
        ProviderKind::Anthropic => vec![
            ("content-type".into(), "application/json".into()),
            ("x-api-key".into(), settings.api_key.clone()),
            ("anthropic-version".into(), "2023-06-01".into()),
        ],
        ProviderKind::Openai => vec![
            ("content-type".into(), "application/json".into()),
            (
                "authorization".into(),
                format!("Bearer {}", settings.api_key),
            ),
        ],
    }
}

/// 解析响应文本（Anthropic content[].text 拼接；OpenAI choices[0].message.content）。
pub fn parse_response_text(kind: ProviderKind, resp: &Value) -> Result<String, CloudError> {
    match kind {
        ProviderKind::Anthropic => {
            let blocks = resp
                .get("content")
                .and_then(|c| c.as_array())
                .ok_or_else(|| CloudError::BadResponse("缺 content 数组".into()))?;
            let text: String = blocks
                .iter()
                .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                .collect();
            if text.is_empty() {
                return Err(CloudError::BadResponse("无 text 块".into()));
            }
            Ok(text)
        }
        ProviderKind::Openai => resp
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .map(str::to_string)
            .ok_or_else(|| CloudError::BadResponse("缺 choices[0].message.content".into())),
    }
}

/// 云端客户端。
pub struct CloudClient<'a> {
    transport: &'a dyn LlmTransport,
}

impl<'a> CloudClient<'a> {
    pub fn new(transport: &'a dyn LlmTransport) -> Self {
        CloudClient { transport }
    }

    pub fn complete(
        &self,
        settings: &ProviderSettings,
        msg: &ChatMessage,
        max_tokens: u32,
    ) -> Result<String, CloudError> {
        if settings.api_key.trim().is_empty() {
            return Err(CloudError::MissingApiKey);
        }
        let headers = build_headers(settings.kind, settings);
        let owned: Vec<(&str, &str)> = headers
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let body = build_request_body(settings.kind, settings, msg, max_tokens);
        let resp = self
            .transport
            .post(
                &settings.kind.messages_url(&settings.effective_base_url()),
                &owned,
                &body,
            )
            .map_err(CloudError::Transport)?;
        parse_response_text(settings.kind, &resp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockTransport {
        canned: Value,
        last: std::cell::RefCell<Option<(String, Vec<(String, String)>, Value)>>,
    }

    impl LlmTransport for MockTransport {
        fn post(
            &self,
            url: &str,
            headers: &[(&str, &str)],
            body: &Value,
        ) -> Result<Value, String> {
            *self.last.borrow_mut() = Some((
                url.to_string(),
                headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                body.clone(),
            ));
            Ok(self.canned.clone())
        }
    }

    fn settings(kind: ProviderKind) -> ProviderSettings {
        ProviderSettings {
            kind,
            base_url: String::new(),
            api_key: "sk-test".into(),
            model: "m1".into(),
        }
    }

    #[test]
    fn anthropic_request_shape_and_parse() {
        let t = MockTransport {
            canned: json!({"content": [{"type": "text", "text": "你好"}, {"type": "text", "text": "，世界"}]}),
            last: Default::default(),
        };
        let c = CloudClient::new(&t);
        let msg = ChatMessage {
            system: Some("sys".into()),
            user: "usr".into(),
        };
        let out = c.complete(&settings(ProviderKind::Anthropic), &msg, 512).unwrap();
        assert_eq!(out, "你好，世界");

        let (url, headers, body) = t.last.borrow().clone().unwrap();
        assert_eq!(url, "https://api.anthropic.com/v1/messages");
        assert!(headers.iter().any(|(k, v)| k == "x-api-key" && v == "sk-test"));
        assert!(headers
            .iter()
            .any(|(k, v)| k == "anthropic-version" && v == "2023-06-01"));
        assert_eq!(body["system"], "sys");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["max_tokens"], 512);
    }

    #[test]
    fn openai_request_shape_and_parse() {
        let t = MockTransport {
            canned: json!({"choices": [{"message": {"role": "assistant", "content": "OK"}}]}),
            last: Default::default(),
        };
        let c = CloudClient::new(&t);
        let s = ProviderSettings {
            kind: ProviderKind::Openai,
            base_url: "https://gateway.local/v1/".into(), // 尾斜杠归一
            api_key: "k".into(),
            model: "gpt-x".into(),
        };
        let msg = ChatMessage {
            system: Some("sys".into()),
            user: "usr".into(),
        };
        let out = c.complete(&s, &msg, 256).unwrap();
        assert_eq!(out, "OK");

        let (url, headers, body) = t.last.borrow().clone().unwrap();
        assert_eq!(url, "https://gateway.local/v1/chat/completions");
        assert!(headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer k"));
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "usr");
    }

    #[test]
    fn missing_key_and_bad_response() {
        let t = MockTransport {
            canned: json!({}),
            last: Default::default(),
        };
        let c = CloudClient::new(&t);
        let mut s = settings(ProviderKind::Anthropic);
        s.api_key = " ".into();
        assert!(matches!(
            c.complete(&s, &ChatMessage::user_only("x"), 128),
            Err(CloudError::MissingApiKey)
        ));
        s.api_key = "k".into();
        assert!(matches!(
            c.complete(&s, &ChatMessage::user_only("x"), 128),
            Err(CloudError::BadResponse(_))
        ));
    }

    #[test]
    fn provider_parse() {
        assert_eq!(ProviderKind::parse("Anthropic"), Some(ProviderKind::Anthropic));
        assert_eq!(ProviderKind::parse(" openai "), Some(ProviderKind::Openai));
        assert_eq!(ProviderKind::parse("ollama"), None);
    }
}

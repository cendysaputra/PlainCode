//! Claude Messages API over raw HTTP with server-sent events.
//!
//! Rust has no official Anthropic SDK, so this speaks the REST API directly:
//! `POST /v1/messages` with `stream: true`, then reads the event stream.

use std::time::Duration;

use serde_json::{json, Value};

use super::stream::{SseEvent, SseParser};
use super::{body_text, pump, send, CancellationToken, ChatRequest, Chunk, LlmError, Outcome};
use crate::settings::Effort;

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
pub const MODELS_URL: &str = "https://api.anthropic.com/v1/models";
const LABEL: &str = "Claude";
pub const API_VERSION: &str = "2026-10-21";
/// Beta that lets the API retry a declined request on a fallback model.
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Room for long explanations; the stream keeps long answers from timing out.
pub const MAX_TOKENS: u32 = 64_000;
/// Give up when the server sends nothing (not even a ping) for this long.
const IDLE_TIMEOUT: Duration = Duration::from_secs(120);

/// Generation number of a model id like `claude-opus-5-5` (5) or
/// `claude-sonnet-4-6` (4), if it has one.
fn generation(model: &str) -> Option<(&str, u32, u32)> {
    let rest = model.strip_prefix("claude-")?;
    let mut parts = rest.split('-');
    let family = parts.next()?;
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts
        .next()
        .and_then(|p| if p.len() <= 2 { p.parse().ok() } else { None })
        .unwrap_or(0);
    Some((family, major, minor))
}

/// Whether the model takes `output_config.effort`.
pub fn supports_effort(model: &str) -> bool {
    match generation(model) {
        Some((_, major, _)) if major >= 5 => true,
        Some(("opus", 4, minor)) => minor >= 5,
        Some(("sonnet", 4, minor)) => minor >= 6,
        _ => false,
    }
}

/// Whether the model takes server-side `fallbacks`. Haiku has none.
pub fn supports_fallbacks(model: &str) -> bool {
    match generation(model) {
        Some(("haiku", _, _)) => false,
        Some((_, major, _)) => major >= 5,
        None => false,
    }
}

/// The JSON body for one streamed request.
pub fn build_body(req: &ChatRequest, effort: Effort) -> Value {
    let mut body = json!({
        "model": req.model,
        "max_tokens": MAX_TOKENS,
        "stream": true,
        "system": req.system,
        "messages": [
            {"role": "user", "content": req.user}
        ],
    });
    if supports_effort(&req.model) {
        body["output_config"] = json!({ "effort": effort.as_str() });
    }
    if supports_fallbacks(&req.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

/// Turns the event stream into chunks and remembers how it ended.
#[derive(Debug, Default)]
pub struct EventHandler {
    stop_reason: Option<String>,
    refusal_category: Option<String>,
    stopped: bool,
}

impl EventHandler {
    pub fn handle(&mut self, event: &SseEvent) -> Result<Option<Chunk>, LlmError> {
        if event.data.is_empty() {
            return Ok(None);
        }
        let data: Value = serde_json::from_str(&event.data)
            .map_err(|e| LlmError::Stream(format!("bad event JSON: {e}")))?;
        let kind = data["type"]
            .as_str()
            .or(event.event.as_deref())
            .unwrap_or_default();
        match kind {
            "content_block_delta" => {
                let delta = &data["delta"];
                if delta["type"] == "text_delta" {
                    if let Some(text) = delta["text"].as_str() {
                        if !text.is_empty() {
                            return Ok(Some(Chunk::Text(text.to_string())));
                        }
                    }
                }
                // thinking_delta, signature_delta and the rest are not shown.
                Ok(None)
            }
            "content_block_start" => {
                let block = &data["content_block"];
                if block["type"] == "fallback" {
                    let to = block["to"]["model"].as_str().unwrap_or("model cadangan");
                    return Ok(Some(Chunk::Notice(format!(
                        "Model utama menolak permintaan ini, jadi jawabannya diteruskan oleh {to}."
                    ))));
                }
                Ok(None)
            }
            "message_delta" => {
                if let Some(reason) = data["delta"]["stop_reason"].as_str() {
                    self.stop_reason = Some(reason.to_string());
                }
                let category = data["delta"]["stop_details"]["category"]
                    .as_str()
                    .or_else(|| data["stop_details"]["category"].as_str());
                if let Some(category) = category {
                    self.refusal_category = Some(category.to_string());
                }
                Ok(None)
            }
            "message_stop" => {
                self.stopped = true;
                Ok(None)
            }
            "error" => {
                let error = &data["error"];
                let kind = error["type"].as_str().unwrap_or("error").to_string();
                let status = match kind.as_str() {
                    "overloaded_error" => 529,
                    "rate_limit_error" => 429,
                    "api_error" => 500,
                    _ => 500,
                };
                Err(LlmError::Api {
                    status,
                    kind,
                    message: error["message"].as_str().unwrap_or_default().to_string(),
                })
            }
            // message_start, content_block_stop, ping
            _ => Ok(None),
        }
    }

    pub fn finish(self) -> Result<Outcome, LlmError> {
        match self.stop_reason.as_deref() {
            Some("refusal") => Err(LlmError::Refused {
                category: self.refusal_category,
            }),
            Some("max_tokens") => Ok(Outcome { truncated: true }),
            Some(_) => Ok(Outcome::default()),
            None if self.stopped => Ok(Outcome::default()),
            None => Err(LlmError::Stream(
                "koneksi tertutup sebelum jawaban selesai".into(),
            )),
        }
    }
}

/// Parse a non-2xx response body into an API error.
pub fn api_error(status: u16, body: &str) -> LlmError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let (kind, message) = match parsed {
        Some(v) => (
            v["error"]["type"].as_str().unwrap_or("error").to_string(),
            v["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        ),
        None => ("error".to_string(), body.chars().take(300).collect()),
    };
    LlmError::Api {
        status,
        kind,
        message,
    }
}

/// Stream one explanation. `on_chunk` gets text as it arrives.
pub async fn stream(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: &str,
    req: &ChatRequest,
    effort: Effort,
    cancel: &CancellationToken,
    mut on_chunk: impl FnMut(Chunk),
) -> Result<Outcome, LlmError> {
    let body = build_body(req, effort);
    let mut builder = client
        .post(endpoint)
        .header("x-api-key", api_key)
        .header("anthropic-version", API_VERSION)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream");
    if supports_fallbacks(&req.model) {
        builder = builder.header("anthropic-beta", FALLBACK_BETA);
    }

    let response = send(builder.json(&body), LABEL, endpoint, cancel).await?;
    let status = response.status();
    if !status.is_success() {
        let text = body_text(response, cancel).await?;
        return Err(api_error(status.as_u16(), &text));
    }

    let mut parser = SseParser::default();
    let mut handler = EventHandler::default();
    pump(response, cancel, IDLE_TIMEOUT, |bytes| {
        for event in parser.push(bytes) {
            if let Some(out) = handler.handle(&event)? {
                on_chunk(out);
            }
        }
        Ok(())
    })
    .await?;
    for event in parser.finish() {
        if let Some(out) = handler.handle(&event)? {
            on_chunk(out);
        }
    }
    handler.finish()
}

/// Model ids available to this API key, newest first as the API returns them.
pub async fn list_models(client: &reqwest::Client, api_key: &str) -> Result<Vec<String>, LlmError> {
    list_models_at(client, MODELS_URL, api_key).await
}

async fn list_models_at(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
) -> Result<Vec<String>, LlmError> {
    let request = client
        .get(url)
        .query(&[("limit", "1000")])
        .header("x-api-key", api_key)
        .header("anthropic-version", API_VERSION)
        .timeout(Duration::from_secs(20));
    let response = send(request, LABEL, url, &CancellationToken::new()).await?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let data: Value = serde_json::from_str(&text)
        .map_err(|e| LlmError::Stream(format!("bad models JSON: {e}")))?;
    Ok(data["data"]
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|m| m["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::mock_server::{closed_port_url, serve, Reply};
    use crate::llm::remote_client as client;

    fn request(model: &str) -> ChatRequest {
        ChatRequest {
            model: model.into(),
            system: "sistem".into(),
            user: "jelaskan".into(),
        }
    }

    fn sse(kind: &str, data: Value) -> String {
        format!("event: {kind}\ndata: {data}\n\n")
    }

    fn happy_stream(stop_reason: &str) -> Vec<String> {
        vec![
            sse(
                "message_start",
                json!({"type": "message_start", "message": {"id": "msg_1"}}),
            ),
            sse(
                "content_block_start",
                json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}}),
            ),
            sse(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "hmm"}}),
            ),
            ": keep-alive\n\n".to_string(),
            sse(
                "content_block_start",
                json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}),
            ),
            sse(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "**Ringkasan:** "}}),
            ),
            sse("ping", json!({"type": "ping"})),
            sse(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "mencetak angka ✓"}}),
            ),
            sse(
                "content_block_stop",
                json!({"type": "content_block_stop", "index": 1}),
            ),
            sse(
                "message_delta",
                json!({"type": "message_delta", "delta": {"stop_reason": stop_reason}}),
            ),
            sse("message_stop", json!({"type": "message_stop"})),
        ]
    }

    /// Split the stream at awkward places (inside lines and inside "✓").
    fn rechunk(parts: Vec<String>) -> Vec<Vec<u8>> {
        parts
            .concat()
            .into_bytes()
            .chunks(7)
            .map(<[u8]>::to_vec)
            .collect()
    }

    #[test]
    fn model_capabilities() {
        assert!(supports_effort("claude-opus-5-5"));
        assert!(supports_effort("claude-sonnet-5"));
        assert!(supports_effort("claude-haiku-5-5"));
        assert!(supports_effort("claude-opus-4-5"));
        assert!(supports_effort("claude-sonnet-4-6"));
        assert!(!supports_effort("claude-sonnet-4-5"));
        assert!(!supports_effort("claude-haiku-4-5"));
        assert!(!supports_effort("claude-sonnet-4-5-20250929"));
        assert!(!supports_effort("gpt-4"));

        assert!(supports_fallbacks("claude-opus-5-5"));
        assert!(supports_fallbacks("claude-fable-5-2"));
        assert!(!supports_fallbacks("claude-haiku-5-5"));
        assert!(!supports_fallbacks("claude-opus-4-8"));
    }

    #[test]
    fn body_has_expected_shape() {
        let body = build_body(&request("claude-opus-5-5"), Effort::High);
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["max_tokens"], MAX_TOKENS);
        assert_eq!(body["stream"], true);
        assert_eq!(body["system"], "sistem");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][0]["content"], "jelaskan");
        assert_eq!(body["output_config"]["effort"], "high");
        assert_eq!(body["fallbacks"], "default");
        assert!(body.get("temperature").is_none());
        assert!(body.get("thinking").is_none());

        let old = build_body(&request("claude-haiku-4-5"), Effort::High);
        assert!(old.get("output_config").is_none());
        assert!(old.get("fallbacks").is_none());
    }

    #[test]
    fn handler_reports_refusal_with_category() {
        let mut h = EventHandler::default();
        let ev = SseEvent {
            event: Some("message_delta".into()),
            data: json!({"type": "message_delta", "delta": {"stop_reason": "refusal", "stop_details": {"category": "cyber"}}}).to_string(),
        };
        assert_eq!(h.handle(&ev).unwrap(), None);
        assert_eq!(
            h.finish().unwrap_err(),
            LlmError::Refused {
                category: Some("cyber".into())
            }
        );
    }

    #[test]
    fn handler_turns_fallback_block_into_notice() {
        let mut h = EventHandler::default();
        let ev = SseEvent {
            event: Some("content_block_start".into()),
            data: json!({"type": "content_block_start", "index": 0, "content_block": {"type": "fallback", "from": {"model": "claude-opus-5-5"}, "to": {"model": "claude-opus-4-8"}}}).to_string(),
        };
        match h.handle(&ev).unwrap() {
            Some(Chunk::Notice(msg)) => assert!(msg.contains("claude-opus-4-8")),
            other => panic!("expected notice, got {other:?}"),
        }
    }

    #[test]
    fn handler_needs_an_end() {
        assert!(matches!(
            EventHandler::default().finish(),
            Err(LlmError::Stream(_))
        ));
    }

    #[test]
    fn api_error_parses_json_and_plain_bodies() {
        let err = api_error(
            401,
            r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
        );
        assert_eq!(
            err,
            LlmError::Api {
                status: 401,
                kind: "authentication_error".into(),
                message: "invalid x-api-key".into()
            }
        );
        assert!(matches!(
            api_error(502, "Bad Gateway"),
            LlmError::Api { status: 502, .. }
        ));
    }

    #[tokio::test]
    async fn streams_text_from_server() {
        let (url, server) = serve(Reply::new(
            200,
            "text/event-stream",
            rechunk(happy_stream("end_turn")),
        ))
        .await;
        let mut text = String::new();
        let outcome = stream(
            &client(),
            &format!("{url}/v1/messages"),
            "sk-ant-test-key-0000000000",
            &request("claude-opus-5-5"),
            Effort::Medium,
            &CancellationToken::new(),
            |c| {
                if let Chunk::Text(t) = c {
                    text.push_str(&t)
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(text, "**Ringkasan:** mencetak angka ✓");
        assert_eq!(outcome, Outcome { truncated: false });

        let req = server.await.unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/v1/messages");
        assert_eq!(req.header("x-api-key"), Some("sk-ant-test-key-0000000000"));
        assert_eq!(req.header("anthropic-version"), Some(API_VERSION));
        assert_eq!(req.header("anthropic-beta"), Some(FALLBACK_BETA));
        assert_eq!(req.json()["output_config"]["effort"], "medium");
    }

    #[tokio::test]
    async fn reports_truncation() {
        let (url, _server) = serve(Reply::new(
            200,
            "text/event-stream",
            happy_stream("max_tokens"),
        ))
        .await;
        let outcome = stream(
            &client(),
            &url,
            "k",
            &request("claude-opus-5-5"),
            Effort::Low,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap();
        assert!(outcome.truncated);
    }

    #[tokio::test]
    async fn maps_http_errors() {
        let body = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}).to_string();
        let (url, _server) = serve(Reply::new(401, "application/json", vec![body])).await;
        let err = stream(
            &client(),
            &url,
            "bad",
            &request("claude-opus-5-5"),
            Effort::Medium,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "auth");
    }

    #[tokio::test]
    async fn maps_error_events_mid_stream() {
        let chunks = vec![
            sse(
                "message_start",
                json!({"type": "message_start", "message": {}}),
            ),
            sse(
                "error",
                json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}),
            ),
        ];
        let (url, _server) = serve(Reply::new(200, "text/event-stream", chunks)).await;
        let err = stream(
            &client(),
            &url,
            "k",
            &request("claude-opus-5-5"),
            Effort::Medium,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(err.user_message().contains("sibuk"));
    }

    #[tokio::test]
    async fn cancel_stops_the_stream() {
        let reply = Reply::new(200, "text/event-stream", happy_stream("end_turn"))
            .with_delay(Duration::from_millis(200));
        let (url, _server) = serve(reply).await;
        let cancel = CancellationToken::new();
        let trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            trigger.cancel();
        });
        let err = stream(
            &client(),
            &url,
            "k",
            &request("claude-opus-5-5"),
            Effort::Medium,
            &cancel,
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err, LlmError::Cancelled);
    }

    #[tokio::test]
    async fn lists_models() {
        let body = json!({"data": [{"id": "claude-opus-5-5"}, {"id": "claude-haiku-5-5"}], "has_more": false}).to_string();
        let (url, server) = serve(Reply::new(200, "application/json", [body])).await;
        let models = list_models_at(&client(), &format!("{url}/v1/models"), "k")
            .await
            .unwrap();
        assert_eq!(models, vec!["claude-opus-5-5", "claude-haiku-5-5"]);
        let req = server.await.unwrap();
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/v1/models?limit=1000");
        assert_eq!(req.header("x-api-key"), Some("k"));
    }

    #[tokio::test]
    async fn connection_refused_is_reported() {
        let url = closed_port_url().await;
        let err = stream(
            &client(),
            &url,
            "k",
            &request("claude-opus-5-5"),
            Effort::Medium,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(matches!(err.code(), "network" | "unreachable"), "{err:?}");
    }
}

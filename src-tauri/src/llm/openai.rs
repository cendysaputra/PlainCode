//! OpenAI Chat Completions, also used for every OpenAI-compatible server
//! (OpenRouter, Groq, LM Studio, vLLM, llama.cpp server, Ollama's `/v1`, …).
//!
//! `POST {base}/chat/completions` with `stream: true` returns server-sent
//! events whose data is a JSON chunk, ending with `data: [DONE]`.

use std::time::Duration;

use serde_json::{json, Value};

use super::stream::{SseEvent, SseParser};
use super::{body_text, pump, send, CancellationToken, ChatRequest, Chunk, LlmError, Outcome};

/// Some hosted models think for a while before the first token.
const IDLE_TIMEOUT: Duration = Duration::from_secs(180);

pub fn build_body(req: &ChatRequest) -> Value {
    // No token limit: newer OpenAI models reject `max_tokens`, and servers
    // disagree on the replacement. Their defaults are long enough.
    json!({
        "model": req.model,
        "stream": true,
        "messages": [
            {"role": "system", "content": req.system},
            {"role": "user", "content": req.user}
        ]
    })
}

fn join(base_url: &str, path: &str) -> String {
    format!("{}/{path}", base_url.trim_end_matches('/'))
}

/// Parse a non-2xx response body into an error.
pub fn api_error(provider: &str, status: u16, body: &str, model: &str) -> LlmError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let error = parsed.as_ref().map(|v| &v["error"]);
    let message = error
        .and_then(|e| e["message"].as_str().or_else(|| e.as_str()))
        .map(str::to_string)
        .unwrap_or_else(|| body.chars().take(300).collect());
    let kind = error
        .and_then(|e| e["code"].as_str().or_else(|| e["type"].as_str()))
        .unwrap_or("error")
        .to_string();
    if kind == "model_not_found" {
        return LlmError::ModelNotFound {
            provider: provider.to_string(),
            model: model.to_string(),
        };
    }
    LlmError::Api {
        status,
        kind,
        message,
    }
}

/// Turns stream chunks into text and remembers how it ended.
#[derive(Debug, Default)]
pub struct EventHandler {
    finish_reason: Option<String>,
    done: bool,
}

impl EventHandler {
    pub fn handle(&mut self, event: &SseEvent) -> Result<Option<Chunk>, LlmError> {
        let data = event.data.trim();
        if data.is_empty() {
            return Ok(None);
        }
        if data == "[DONE]" {
            self.done = true;
            return Ok(None);
        }
        let value: Value = serde_json::from_str(data)
            .map_err(|e| LlmError::Stream(format!("bad event JSON: {e}")))?;
        if let Some(error) = value.get("error") {
            return Err(LlmError::Api {
                status: error["code"].as_u64().unwrap_or(500) as u16,
                kind: error["type"].as_str().unwrap_or("error").to_string(),
                message: error["message"].as_str().unwrap_or_default().to_string(),
            });
        }
        let choice = &value["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish_reason = Some(reason.to_string());
        }
        let delta = &choice["delta"];
        if let Some(refusal) = delta["refusal"].as_str().filter(|r| !r.is_empty()) {
            return Ok(Some(Chunk::Notice(format!("Model menolak: {refusal}"))));
        }
        Ok(delta["content"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(|t| Chunk::Text(t.to_string())))
    }

    pub fn finish(self) -> Result<Outcome, LlmError> {
        match self.finish_reason.as_deref() {
            Some("length") => Ok(Outcome { truncated: true }),
            Some("content_filter") => Err(LlmError::Refused { category: None }),
            Some(_) => Ok(Outcome::default()),
            // Some servers end with [DONE] and no finish_reason.
            None if self.done => Ok(Outcome::default()),
            None => Err(LlmError::Stream(
                "koneksi tertutup sebelum jawaban selesai".into(),
            )),
        }
    }
}

/// Stream one explanation. `provider` is the name shown in error messages.
pub async fn stream(
    client: &reqwest::Client,
    provider: &str,
    base_url: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
    cancel: &CancellationToken,
    mut on_chunk: impl FnMut(Chunk),
) -> Result<Outcome, LlmError> {
    let mut builder = client
        .post(join(base_url, "chat/completions"))
        .header("accept", "text/event-stream")
        .json(&build_body(req));
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        builder = builder.bearer_auth(key);
    }
    let response = send(builder, provider, base_url, cancel).await?;
    let status = response.status();
    if !status.is_success() {
        let text = body_text(response, cancel).await?;
        return Err(api_error(provider, status.as_u16(), &text, &req.model));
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

/// Model ids from `GET {base}/models`, sorted.
pub async fn list_models(
    client: &reqwest::Client,
    provider: &str,
    base_url: &str,
    api_key: Option<&str>,
) -> Result<Vec<String>, LlmError> {
    let mut builder = client
        .get(join(base_url, "models"))
        .timeout(Duration::from_secs(20));
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        builder = builder.bearer_auth(key);
    }
    let response = send(builder, provider, base_url, &CancellationToken::new()).await?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(api_error(provider, status.as_u16(), &text, ""));
    }
    let data: Value = serde_json::from_str(&text)
        .map_err(|e| LlmError::Stream(format!("bad models JSON: {e}")))?;
    let mut names: Vec<String> = data["data"]
        .as_array()
        .or_else(|| data["models"].as_array())
        .map(|models| {
            models
                .iter()
                .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::local_client as client;
    use crate::llm::mock_server::{closed_port_url, serve, Reply};

    fn request() -> ChatRequest {
        ChatRequest {
            model: "some-model".into(),
            system: "sistem".into(),
            user: "jelaskan".into(),
        }
    }

    fn chunk(content: &str, finish: Option<&str>) -> String {
        let data = json!({
            "id": "c1",
            "object": "chat.completion.chunk",
            "choices": [{"index": 0, "delta": {"content": content}, "finish_reason": finish}]
        });
        format!("data: {data}\n\n")
    }

    #[test]
    fn body_has_system_and_user_messages_and_no_token_limit() {
        let body = build_body(&request());
        assert_eq!(body["model"], "some-model");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], "user");
        assert!(body.get("max_tokens").is_none());
        assert!(body.get("temperature").is_none());
    }

    #[test]
    fn finish_reasons_map_to_outcomes() {
        let mut h = EventHandler::default();
        h.handle(&SseEvent {
            event: None,
            data: chunk("", Some("length"))
                .trim_start_matches("data: ")
                .trim()
                .into(),
        })
        .unwrap();
        assert_eq!(h.finish().unwrap(), Outcome { truncated: true });

        let mut h = EventHandler::default();
        h.handle(&SseEvent {
            event: None,
            data: chunk("", Some("content_filter"))
                .trim_start_matches("data: ")
                .trim()
                .into(),
        })
        .unwrap();
        assert!(matches!(h.finish(), Err(LlmError::Refused { .. })));

        let mut h = EventHandler::default();
        h.handle(&SseEvent {
            event: None,
            data: "[DONE]".into(),
        })
        .unwrap();
        assert_eq!(h.finish().unwrap(), Outcome::default());

        assert!(EventHandler::default().finish().is_err());
    }

    #[test]
    fn api_errors_are_parsed() {
        let err = api_error(
            "OpenAI",
            404,
            r#"{"error":{"message":"The model `x` does not exist","type":"invalid_request_error","code":"model_not_found"}}"#,
            "x",
        );
        assert_eq!(err.code(), "model_not_found");
        let err = api_error(
            "OpenAI",
            401,
            r#"{"error":{"message":"Incorrect API key","type":"invalid_request_error","code":"invalid_api_key"}}"#,
            "x",
        );
        assert_eq!(err.code(), "auth");
        // Some compatible servers send {"error": "text"}.
        let err = api_error("LM Studio", 400, r#"{"error":"bad"}"#, "x");
        assert!(matches!(err, LlmError::Api { message, .. } if message == "bad"));
    }

    #[tokio::test]
    async fn streams_chunks_with_bearer_key() {
        let body = [
            chunk("Baris 1 ", None),
            ": OPENROUTER PROCESSING\n\n".to_string(),
            chunk("mencetak ✓", None),
            chunk("", Some("stop")),
            "data: [DONE]\n\n".to_string(),
        ]
        .concat();
        let parts: Vec<Vec<u8>> = body.into_bytes().chunks(6).map(<[u8]>::to_vec).collect();
        let (url, server) = serve(Reply::new(200, "text/event-stream", parts)).await;
        let mut text = String::new();
        let outcome = stream(
            &client(),
            "OpenAI",
            &format!("{url}/v1/"),
            Some("sk-test"),
            &request(),
            &CancellationToken::new(),
            |c| {
                if let Chunk::Text(t) = c {
                    text.push_str(&t)
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(text, "Baris 1 mencetak ✓");
        assert!(!outcome.truncated);
        let req = server.await.unwrap();
        assert_eq!(req.path, "/v1/chat/completions");
        assert_eq!(req.header("authorization"), Some("Bearer sk-test"));
        assert_eq!(req.json()["messages"][1]["content"], "jelaskan");
    }

    #[tokio::test]
    async fn local_server_without_key_sends_no_auth_header() {
        let body = [chunk("ok", Some("stop")), "data: [DONE]\n\n".to_string()].concat();
        let (url, server) = serve(Reply::new(200, "text/event-stream", [body])).await;
        stream(
            &client(),
            "LM Studio",
            &url,
            None,
            &request(),
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(server.await.unwrap().header("authorization"), None);
    }

    #[tokio::test]
    async fn stopped_local_server_is_unreachable() {
        let url = closed_port_url().await;
        let err = stream(
            &client(),
            "LM Studio",
            &url,
            None,
            &request(),
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "unreachable");
    }

    #[tokio::test]
    async fn lists_models_sorted() {
        let body =
            json!({"object": "list", "data": [{"id": "b-model"}, {"id": "a-model"}]}).to_string();
        let (url, server) = serve(Reply::new(200, "application/json", [body])).await;
        let models = list_models(&client(), "OpenAI", &format!("{url}/v1"), Some("k"))
            .await
            .unwrap();
        assert_eq!(models, vec!["a-model", "b-model"]);
        assert_eq!(server.await.unwrap().path, "/v1/models");
    }
}

//! Google Gemini API (`generativelanguage.googleapis.com`).
//!
//! `POST {base}/models/{model}:streamGenerateContent?alt=sse` streams
//! `GenerateContentResponse` objects as server-sent events.

use std::time::Duration;

use serde_json::{json, Value};

use super::stream::{SseEvent, SseParser};
use super::{body_text, pump, send, CancellationToken, ChatRequest, Chunk, LlmError, Outcome};

const LABEL: &str = "Gemini";
const IDLE_TIMEOUT: Duration = Duration::from_secs(180);

pub fn build_body(req: &ChatRequest) -> Value {
    json!({
        "systemInstruction": {"parts": [{"text": req.system}]},
        "contents": [
            {"role": "user", "parts": [{"text": req.user}]}
        ]
    })
}

fn model_path(model: &str) -> String {
    format!("models/{}", model.trim().trim_start_matches("models/"))
}

pub fn api_error(status: u16, body: &str, model: &str) -> LlmError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let error = parsed.as_ref().map(|v| &v["error"]);
    let message = error
        .and_then(|e| e["message"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| body.chars().take(300).collect());
    let kind = error
        .and_then(|e| e["status"].as_str())
        .unwrap_or("error")
        .to_string();
    if status == 404 && !model.is_empty() {
        return LlmError::ModelNotFound {
            provider: LABEL.into(),
            model: model.to_string(),
        };
    }
    // Gemini answers a bad key with 400 INVALID_ARGUMENT; show it as a key problem.
    let status = if body.contains("API_KEY_INVALID") || message.contains("API key not valid") {
        401
    } else {
        status
    };
    LlmError::Api {
        status,
        kind,
        message,
    }
}

#[derive(Debug, Default)]
pub struct EventHandler {
    finish_reason: Option<String>,
    block_reason: Option<String>,
}

impl EventHandler {
    pub fn handle(&mut self, event: &SseEvent) -> Result<Vec<Chunk>, LlmError> {
        let data = event.data.trim();
        if data.is_empty() {
            return Ok(Vec::new());
        }
        let value: Value = serde_json::from_str(data)
            .map_err(|e| LlmError::Stream(format!("bad event JSON: {e}")))?;
        if let Some(error) = value.get("error") {
            return Err(api_error(
                error["code"].as_u64().unwrap_or(500) as u16,
                &value.to_string(),
                "",
            ));
        }
        if let Some(reason) = value["promptFeedback"]["blockReason"].as_str() {
            self.block_reason = Some(reason.to_string());
        }
        let candidate = &value["candidates"][0];
        if let Some(reason) = candidate["finishReason"].as_str() {
            self.finish_reason = Some(reason.to_string());
        }
        let chunks = candidate["content"]["parts"]
            .as_array()
            .map(|parts| {
                parts
                    .iter()
                    // Thought summaries are not part of the answer.
                    .filter(|p| p["thought"] != true)
                    .filter_map(|p| p["text"].as_str())
                    .filter(|t| !t.is_empty())
                    .map(|t| Chunk::Text(t.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        Ok(chunks)
    }

    pub fn finish(self) -> Result<Outcome, LlmError> {
        if let Some(reason) = self.block_reason {
            return Err(LlmError::Refused {
                category: Some(reason.to_lowercase()),
            });
        }
        match self.finish_reason.as_deref() {
            Some("STOP") | Some("FINISH_REASON_UNSPECIFIED") => Ok(Outcome::default()),
            Some("MAX_TOKENS") => Ok(Outcome { truncated: true }),
            Some(
                other @ ("SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII"),
            ) => Err(LlmError::Refused {
                category: Some(other.to_lowercase()),
            }),
            Some(_) => Ok(Outcome::default()),
            None => Err(LlmError::Stream(
                "koneksi tertutup sebelum jawaban selesai".into(),
            )),
        }
    }
}

pub async fn stream(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    req: &ChatRequest,
    cancel: &CancellationToken,
    mut on_chunk: impl FnMut(Chunk),
) -> Result<Outcome, LlmError> {
    let url = format!(
        "{}/{}:streamGenerateContent",
        base_url.trim_end_matches('/'),
        model_path(&req.model)
    );
    let builder = client
        .post(url)
        .query(&[("alt", "sse")])
        .header("x-goog-api-key", api_key)
        .json(&build_body(req));
    let response = send(builder, LABEL, base_url, cancel).await?;
    let status = response.status();
    if !status.is_success() {
        let text = body_text(response, cancel).await?;
        return Err(api_error(status.as_u16(), &text, &req.model));
    }

    let mut parser = SseParser::default();
    let mut handler = EventHandler::default();
    pump(response, cancel, IDLE_TIMEOUT, |bytes| {
        for event in parser.push(bytes) {
            handler.handle(&event)?.into_iter().for_each(&mut on_chunk);
        }
        Ok(())
    })
    .await?;
    for event in parser.finish() {
        handler.handle(&event)?.into_iter().for_each(&mut on_chunk);
    }
    handler.finish()
}

/// Models that can generate text, without the `models/` prefix, sorted.
pub async fn list_models(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>, LlmError> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let mut names = Vec::new();
    let mut page_token: Option<String> = None;
    // A handful of pages is plenty; stop rather than loop forever.
    for _ in 0..10 {
        let mut builder = client
            .get(&url)
            .query(&[("pageSize", "1000")])
            .header("x-goog-api-key", api_key)
            .timeout(Duration::from_secs(20));
        if let Some(token) = &page_token {
            builder = builder.query(&[("pageToken", token.as_str())]);
        }
        let response = send(builder, LABEL, base_url, &CancellationToken::new()).await?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(api_error(status.as_u16(), &text, ""));
        }
        let data: Value = serde_json::from_str(&text)
            .map_err(|e| LlmError::Stream(format!("bad models JSON: {e}")))?;
        if let Some(models) = data["models"].as_array() {
            for m in models {
                let generates = m["supportedGenerationMethods"]
                    .as_array()
                    .map(|methods| methods.iter().any(|x| x == "generateContent"))
                    .unwrap_or(true);
                if let (true, Some(name)) = (generates, m["name"].as_str()) {
                    names.push(name.trim_start_matches("models/").to_string());
                }
            }
        }
        page_token = data["nextPageToken"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_string);
        if page_token.is_none() {
            break;
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::local_client as client;
    use crate::llm::mock_server::{serve, Reply};

    fn request() -> ChatRequest {
        ChatRequest {
            model: "models/some-model".into(),
            system: "sistem".into(),
            user: "jelaskan".into(),
        }
    }

    fn event(value: Value) -> SseEvent {
        SseEvent {
            event: None,
            data: value.to_string(),
        }
    }

    #[test]
    fn body_uses_system_instruction() {
        let body = build_body(&request());
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "sistem");
        assert_eq!(body["contents"][0]["role"], "user");
        assert_eq!(body["contents"][0]["parts"][0]["text"], "jelaskan");
    }

    #[test]
    fn thoughts_are_skipped_and_reasons_mapped() {
        let mut h = EventHandler::default();
        let chunks = h
            .handle(&event(json!({"candidates": [{"content": {"parts": [
                {"text": "mikir", "thought": true},
                {"text": "Jawaban"}
            ]}}]})))
            .unwrap();
        assert_eq!(chunks, vec![Chunk::Text("Jawaban".into())]);
        h.handle(&event(
            json!({"candidates": [{"finishReason": "MAX_TOKENS"}]}),
        ))
        .unwrap();
        assert_eq!(h.finish().unwrap(), Outcome { truncated: true });

        let mut h = EventHandler::default();
        h.handle(&event(json!({"promptFeedback": {"blockReason": "SAFETY"}})))
            .unwrap();
        assert!(matches!(h.finish(), Err(LlmError::Refused { .. })));
    }

    #[test]
    fn bad_key_reads_as_auth_error() {
        let body = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#;
        assert_eq!(api_error(400, body, "m").code(), "auth");
        assert_eq!(api_error(404, "{}", "m").code(), "model_not_found");
    }

    #[tokio::test]
    async fn streams_text() {
        let body = [
            format!("data: {}\r\n\r\n", json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Baris 1 "}]}}]})),
            format!("data: {}\r\n\r\n", json!({"candidates": [{"content": {"parts": [{"text": "mencetak ✓"}]}, "finishReason": "STOP"}]})),
        ]
        .concat();
        let parts: Vec<Vec<u8>> = body.into_bytes().chunks(9).map(<[u8]>::to_vec).collect();
        let (url, server) = serve(Reply::new(200, "text/event-stream", parts)).await;
        let mut text = String::new();
        let outcome = stream(
            &client(),
            &format!("{url}/v1beta"),
            "g-key",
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
        assert_eq!(
            req.path,
            "/v1beta/models/some-model:streamGenerateContent?alt=sse"
        );
        assert_eq!(req.header("x-goog-api-key"), Some("g-key"));
    }

    #[tokio::test]
    async fn lists_text_models_without_prefix() {
        let body = json!({"models": [
            {"name": "models/zeta", "supportedGenerationMethods": ["generateContent", "countTokens"]},
            {"name": "models/embed", "supportedGenerationMethods": ["embedContent"]},
            {"name": "models/alpha", "supportedGenerationMethods": ["generateContent"]}
        ]})
        .to_string();
        let (url, server) = serve(Reply::new(200, "application/json", [body])).await;
        let models = list_models(&client(), &url, "g-key").await.unwrap();
        assert_eq!(models, vec!["alpha", "zeta"]);
        assert_eq!(server.await.unwrap().path, "/models?pageSize=1000");
    }
}

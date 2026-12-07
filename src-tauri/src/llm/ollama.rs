//! Local models through Ollama's HTTP API (`/api/chat`, `/api/tags`).
//!
//! Ollama streams newline-delimited JSON: one object per line, the last one
//! has `"done": true`.

use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{json, Value};

use super::stream::LineSplitter;
use super::{CancellationToken, ChatRequest, Chunk, LlmError, Outcome};

/// Context window asked of Ollama. Its default is small enough to cut off a
/// 300-line selection plus the system prompt.
pub const NUM_CTX: u32 = 16_384;
/// Local models can take a while to load into memory before the first token.
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// HTTP client for Ollama. Ollama runs on this machine, so skip any proxy.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .build()
        .expect("reqwest client")
}

pub fn build_body(req: &ChatRequest) -> Value {
    json!({
        "model": req.model,
        "stream": true,
        "messages": [
            {"role": "system", "content": req.system},
            {"role": "user", "content": req.user}
        ],
        "options": {"num_ctx": NUM_CTX}
    })
}

fn network_error(base_url: &str, e: reqwest::Error) -> LlmError {
    if e.is_connect() || e.is_timeout() {
        LlmError::OllamaUnavailable {
            url: base_url.to_string(),
        }
    } else {
        LlmError::Network(e.without_url().to_string())
    }
}

fn error_from_body(status: u16, body: &str, model: &str) -> LlmError {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(300).collect());
    if status == 404 || message.contains("not found") {
        return LlmError::ModelNotFound {
            model: model.to_string(),
        };
    }
    LlmError::Api {
        status,
        kind: "ollama_error".into(),
        message,
    }
}

/// Handles one NDJSON line. Returns the text in it, and whether it was the last.
pub fn handle_line(line: &str, model: &str) -> Result<(Option<Chunk>, Option<Outcome>), LlmError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok((None, None));
    }
    let data: Value = serde_json::from_str(line)
        .map_err(|e| LlmError::Stream(format!("bad Ollama JSON: {e}")))?;
    if let Some(error) = data["error"].as_str() {
        return Err(error_from_body(
            500,
            &json!({ "error": error }).to_string(),
            model,
        ));
    }
    let text = data["message"]["content"]
        .as_str()
        .filter(|t| !t.is_empty())
        .map(|t| Chunk::Text(t.to_string()));
    let outcome = if data["done"] == true {
        Some(Outcome {
            truncated: data["done_reason"] == "length",
        })
    } else {
        None
    };
    Ok((text, outcome))
}

/// Stream one explanation from a local model.
pub async fn stream(
    client: &reqwest::Client,
    base_url: &str,
    req: &ChatRequest,
    cancel: &CancellationToken,
    mut on_chunk: impl FnMut(Chunk),
) -> Result<Outcome, LlmError> {
    let url = format!("{}/api/chat", base_url.trim_end_matches('/'));
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(LlmError::Cancelled),
        r = client.post(&url).json(&build_body(req)).send() => r.map_err(|e| network_error(base_url, e))?,
    };
    let status = response.status();
    if !status.is_success() {
        let body = tokio::select! {
            _ = cancel.cancelled() => return Err(LlmError::Cancelled),
            t = response.text() => t.unwrap_or_default(),
        };
        return Err(error_from_body(status.as_u16(), &body, &req.model));
    }

    let mut lines = LineSplitter::default();
    let mut bytes = response.bytes_stream();
    let mut outcome = None;
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(LlmError::Cancelled),
            n = tokio::time::timeout(IDLE_TIMEOUT, bytes.next()) => n,
        };
        let chunk = match next {
            Err(_) => return Err(LlmError::Stream("Ollama tidak merespons".into())),
            Ok(None) => break,
            Ok(Some(Err(e))) => return Err(LlmError::Stream(e.without_url().to_string())),
            Ok(Some(Ok(chunk))) => chunk,
        };
        for line in lines.push(&chunk) {
            let (text, done) = handle_line(&line, &req.model)?;
            if let Some(text) = text {
                on_chunk(text);
            }
            if done.is_some() {
                outcome = done;
            }
        }
    }
    if let Some(line) = lines.finish() {
        let (text, done) = handle_line(&line, &req.model)?;
        if let Some(text) = text {
            on_chunk(text);
        }
        if done.is_some() {
            outcome = done;
        }
    }
    outcome.ok_or_else(|| LlmError::Stream("Ollama berhenti sebelum jawaban selesai".into()))
}

/// Names of the models installed in Ollama, sorted.
pub async fn list_models(
    client: &reqwest::Client,
    base_url: &str,
) -> Result<Vec<String>, LlmError> {
    let url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let response = client
        .get(&url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| network_error(base_url, e))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| LlmError::Network(e.without_url().to_string()))?;
    if !status.is_success() {
        return Err(LlmError::Api {
            status: status.as_u16(),
            kind: "ollama_error".into(),
            message: body.chars().take(300).collect(),
        });
    }
    let data: Value = serde_json::from_str(&body)
        .map_err(|e| LlmError::Stream(format!("bad Ollama JSON: {e}")))?;
    let mut names: Vec<String> = data["models"]
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|m| m["name"].as_str().or_else(|| m["model"].as_str()))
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
    use crate::llm::mock_server::{closed_port_url, serve, Reply};

    fn request() -> ChatRequest {
        ChatRequest {
            model: "qwen2.5-coder:7b".into(),
            system: "sistem".into(),
            user: "jelaskan".into(),
        }
    }

    fn ndjson(parts: &[Value]) -> String {
        parts.iter().map(|v| format!("{v}\n")).collect()
    }

    #[test]
    fn body_has_system_and_user_messages() {
        let body = build_body(&request());
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "jelaskan");
        assert_eq!(body["options"]["num_ctx"], NUM_CTX);
    }

    #[test]
    fn lines_map_to_chunks_and_outcome() {
        let (text, done) = handle_line(
            r#"{"message":{"role":"assistant","content":"Hai"},"done":false}"#,
            "m",
        )
        .unwrap();
        assert_eq!(text, Some(Chunk::Text("Hai".into())));
        assert_eq!(done, None);

        let (text, done) = handle_line(
            r#"{"message":{"content":""},"done":true,"done_reason":"length"}"#,
            "m",
        )
        .unwrap();
        assert_eq!(text, None);
        assert_eq!(done, Some(Outcome { truncated: true }));

        assert_eq!(handle_line("   ", "m").unwrap(), (None, None));
        assert!(matches!(
            handle_line(r#"{"error":"model 'x' not found"}"#, "x"),
            Err(LlmError::ModelNotFound { .. })
        ));
    }

    #[tokio::test]
    async fn streams_ndjson() {
        let body = ndjson(&[
            json!({"message": {"content": "Baris 1 "}, "done": false}),
            json!({"message": {"content": "mencetak ✓"}, "done": false}),
            json!({"message": {"content": ""}, "done": true, "done_reason": "stop"}),
        ]);
        let chunks: Vec<Vec<u8>> = body.into_bytes().chunks(5).map(<[u8]>::to_vec).collect();
        let (url, server) = serve(Reply::new(200, "application/x-ndjson", chunks)).await;
        let mut text = String::new();
        let outcome = stream(
            &client(),
            &url,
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
        assert_eq!(req.path, "/api/chat");
        assert_eq!(req.json()["model"], "qwen2.5-coder:7b");
    }

    #[tokio::test]
    async fn missing_model_is_reported() {
        let (url, _server) = serve(Reply::new(
            404,
            "application/json",
            [r#"{"error":"model \"qwen2.5-coder:7b\" not found, try pulling it first"}"#],
        ))
        .await;
        let err = stream(
            &client(),
            &url,
            &request(),
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "model_not_found");
    }

    #[tokio::test]
    async fn stopped_server_is_unavailable() {
        let url = closed_port_url().await;
        let err = stream(
            &client(),
            &url,
            &request(),
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err, LlmError::OllamaUnavailable { url: url.clone() });
        let err = list_models(&client(), &url).await.unwrap_err();
        assert_eq!(err.code(), "ollama_unavailable");
    }

    #[tokio::test]
    async fn lists_models_sorted() {
        let body =
            json!({"models": [{"name": "qwen2.5-coder:7b"}, {"name": "llama3.2:3b"}]}).to_string();
        let (url, server) = serve(Reply::new(200, "application/json", [body])).await;
        let models = list_models(&client(), &format!("{url}/")).await.unwrap();
        assert_eq!(models, vec!["llama3.2:3b", "qwen2.5-coder:7b"]);
        assert_eq!(server.await.unwrap().path, "/api/tags");
    }
}

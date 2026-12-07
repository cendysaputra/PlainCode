//! Talking to the model: prompt building, streaming parsers and providers.

pub mod claude;
pub mod gemini;
pub mod ollama;
pub mod openai;
pub mod prompt;
pub mod stream;

#[cfg(test)]
mod mock_server;

use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;

use crate::settings::{Effort, Provider};

pub use tokio_util::sync::CancellationToken;

/// What a provider produces while it streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chunk {
    /// A piece of the Markdown answer.
    Text(String),
    /// Something the user should know that is not part of the answer.
    Notice(String),
}

/// How a finished stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The answer hit the output limit and is cut off.
    pub truncated: bool,
}

/// One request, independent of the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub model: String,
    pub system: String,
    pub user: String,
}

/// Events sent to the web view over a Tauri channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StreamEvent {
    Started {
        provider: String,
        model: String,
        language: Option<String>,
    },
    Text {
        text: String,
    },
    Notice {
        message: String,
    },
    Done {
        truncated: bool,
    },
    Error {
        code: String,
        message: String,
    },
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LlmError {
    #[error("missing API key for {provider:?}")]
    MissingKey { provider: Provider },
    #[error("network error ({provider}): {detail}")]
    Network { provider: String, detail: String },
    #[error("API error {status} ({kind}): {message}")]
    Api {
        status: u16,
        kind: String,
        message: String,
    },
    #[error("request refused (category {category:?})")]
    Refused { category: Option<String> },
    #[error("{provider} is not reachable at {url}")]
    Unreachable { provider: String, url: String },
    #[error("model {model} not found ({provider})")]
    ModelNotFound { provider: String, model: String },
    #[error("stream error: {0}")]
    Stream(String),
    #[error("cancelled")]
    Cancelled,
}

impl LlmError {
    /// Short stable code for the UI.
    pub fn code(&self) -> &'static str {
        match self {
            LlmError::MissingKey { .. } => "missing_key",
            LlmError::Network { .. } => "network",
            LlmError::Api { status: 401, .. } => "auth",
            LlmError::Api { status: 429, .. } => "rate_limit",
            LlmError::Api { .. } => "api",
            LlmError::Refused { .. } => "refusal",
            LlmError::Unreachable { .. } => "unreachable",
            LlmError::ModelNotFound { .. } => "model_not_found",
            LlmError::Stream(_) => "stream",
            LlmError::Cancelled => "cancelled",
        }
    }

    /// A message in plain Indonesian for the UI.
    pub fn user_message(&self) -> String {
        match self {
            LlmError::MissingKey { provider } => {
                let env = crate::secrets::env_vars(*provider)
                    .first()
                    .copied()
                    .unwrap_or_default();
                format!(
                    "API key {} belum diisi. Buka Pengaturan lalu tempel key-nya, atau isi variabel lingkungan {env}.",
                    provider.label()
                )
            }
            LlmError::Network { provider, detail } => {
                format!("Tidak bisa terhubung ke {provider}. Cek koneksi internet. ({detail})")
            }
            LlmError::Api { status, kind, message } => match (*status, kind.as_str()) {
                (401, _) => "API key ditolak. Cek lagi key di Pengaturan.".into(),
                (403, _) => format!("Akses ditolak oleh server: {message}"),
                (404, _) => format!("Model atau alamat tidak ditemukan. Cek Pengaturan. ({message})"),
                (429, _) => "Batas pemakaian API tercapai. Tunggu sebentar lalu coba lagi.".into(),
                (_, "overloaded_error") | (529, _) | (503, _) => {
                    "Server AI sedang sibuk. Coba lagi sebentar lagi.".into()
                }
                (400, _) => format!("Permintaan ditolak server: {message}"),
                _ => format!("Server mengembalikan error {status}: {message}"),
            },
            LlmError::Refused { category } => match category {
                Some(cat) => format!(
                    "Model menolak menjelaskan kode ini (kategori: {cat}). Coba potongan kode lain atau ganti provider."
                ),
                None => "Model menolak menjelaskan kode ini. Coba potongan kode lain atau ganti provider."
                    .into(),
            },
            LlmError::Unreachable { provider, url } if provider == "Ollama" => format!(
                "Ollama tidak bisa dihubungi di {url}. Pastikan Ollama sudah jalan (buka aplikasi Ollama atau jalankan `ollama serve`)."
            ),
            LlmError::Unreachable { provider, url } => format!(
                "{provider} tidak bisa dihubungi di {url}. Pastikan servernya jalan dan alamatnya benar."
            ),
            LlmError::ModelNotFound { provider, model } if provider == "Ollama" => format!(
                "Model Ollama \"{model}\" belum diunduh. Jalankan `ollama pull {model}` dulu, atau pilih model lain di Pengaturan."
            ),
            LlmError::ModelNotFound { provider, model } => format!(
                "Model \"{model}\" tidak ada di {provider}. Pilih model lain di Pengaturan."
            ),
            LlmError::Stream(detail) => {
                format!("Jawaban terputus di tengah jalan. Coba lagi. ({detail})")
            }
            LlmError::Cancelled => "Dihentikan.".into(),
        }
    }

    pub fn to_event(&self) -> StreamEvent {
        match self {
            LlmError::Cancelled => StreamEvent::Cancelled,
            other => StreamEvent::Error {
                code: other.code().to_string(),
                message: other.user_message(),
            },
        }
    }
}

/// Which HTTP client a request should use. Servers on this computer skip the
/// system proxy; everything else goes through it.
pub fn is_local(url: &str) -> bool {
    let rest = url
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    rest.starts_with("[::1]") || matches!(host, "localhost" | "127.0.0.1")
}

/// HTTP client for remote APIs (uses the system proxy if one is set).
pub fn remote_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("PlainCode/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("reqwest client")
}

/// HTTP client for servers on this computer (no proxy).
pub fn local_client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .user_agent(concat!("PlainCode/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("reqwest client")
}

/// Turn a transport error into an `LlmError`. A refused connection to a
/// configured server means it is not running.
pub(crate) fn transport_error(provider: &str, base_url: &str, e: reqwest::Error) -> LlmError {
    if e.is_connect() && (is_local(base_url) || provider == "Ollama") {
        LlmError::Unreachable {
            provider: provider.to_string(),
            url: base_url.to_string(),
        }
    } else {
        LlmError::Network {
            provider: provider.to_string(),
            detail: e.without_url().to_string(),
        }
    }
}

/// Send a request unless the user cancels first.
pub(crate) async fn send(
    builder: reqwest::RequestBuilder,
    provider: &str,
    base_url: &str,
    cancel: &CancellationToken,
) -> Result<reqwest::Response, LlmError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(LlmError::Cancelled),
        r = builder.send() => r.map_err(|e| transport_error(provider, base_url, e)),
    }
}

/// Read a whole (error) body unless the user cancels first.
pub(crate) async fn body_text(
    response: reqwest::Response,
    cancel: &CancellationToken,
) -> Result<String, LlmError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(LlmError::Cancelled),
        t = response.text() => Ok(t.unwrap_or_default()),
    }
}

/// Feed a streamed body to `on_bytes` until it ends, the user cancels, or
/// nothing arrives for `idle`.
pub(crate) async fn pump(
    response: reqwest::Response,
    cancel: &CancellationToken,
    idle: Duration,
    mut on_bytes: impl FnMut(&[u8]) -> Result<(), LlmError>,
) -> Result<(), LlmError> {
    let mut bytes = response.bytes_stream();
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(LlmError::Cancelled),
            n = tokio::time::timeout(idle, bytes.next()) => n,
        };
        match next {
            Err(_) => return Err(LlmError::Stream("server tidak merespons".into())),
            Ok(None) => return Ok(()),
            Ok(Some(Err(e))) => return Err(LlmError::Stream(e.without_url().to_string())),
            Ok(Some(Ok(chunk))) => on_bytes(&chunk)?,
        }
    }
}

/// Everything needed to call one provider.
#[derive(Debug, Clone)]
pub struct Target {
    pub provider: Provider,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    /// Only Claude uses this.
    pub effort: Effort,
}

impl Target {
    fn key(&self) -> Result<&str, LlmError> {
        match self.api_key.as_deref() {
            Some(key) if !key.is_empty() => Ok(key),
            _ => Err(LlmError::MissingKey {
                provider: self.provider,
            }),
        }
    }

    fn client(&self) -> reqwest::Client {
        if self.provider == Provider::Ollama || is_local(&self.base_url) {
            local_client()
        } else {
            remote_client()
        }
    }
}

/// The one entry point the app uses: stream an explanation from whichever
/// provider the user picked.
pub async fn explain(
    target: &Target,
    system: String,
    user: String,
    cancel: &CancellationToken,
    on_chunk: impl FnMut(Chunk),
) -> Result<Outcome, LlmError> {
    let req = ChatRequest {
        model: target.model.clone(),
        system,
        user,
    };
    let client = target.client();
    match target.provider {
        Provider::Claude => {
            claude::stream(
                &client,
                claude::API_URL,
                target.key()?,
                &req,
                target.effort,
                cancel,
                on_chunk,
            )
            .await
        }
        Provider::Openai => {
            openai::stream(
                &client,
                "OpenAI",
                &target.base_url,
                Some(target.key()?),
                &req,
                cancel,
                on_chunk,
            )
            .await
        }
        Provider::Compatible => {
            let label = Provider::Compatible.label();
            openai::stream(
                &client,
                label,
                &target.base_url,
                target.api_key.as_deref(),
                &req,
                cancel,
                on_chunk,
            )
            .await
        }
        Provider::Gemini => {
            gemini::stream(
                &client,
                &target.base_url,
                target.key()?,
                &req,
                cancel,
                on_chunk,
            )
            .await
        }
        Provider::Ollama => ollama::stream(&client, &target.base_url, &req, cancel, on_chunk).await,
    }
}

/// Model names the provider offers, for the settings panel.
pub async fn list_models(target: &Target) -> Result<Vec<String>, LlmError> {
    let client = target.client();
    match target.provider {
        Provider::Claude => claude::list_models(&client, target.key()?).await,
        Provider::Openai => {
            openai::list_models(&client, "OpenAI", &target.base_url, Some(target.key()?)).await
        }
        Provider::Compatible => {
            openai::list_models(
                &client,
                Provider::Compatible.label(),
                &target.base_url,
                target.api_key.as_deref(),
            )
            .await
        }
        Provider::Gemini => gemini::list_models(&client, &target.base_url, target.key()?).await,
        Provider::Ollama => ollama::list_models(&client, &target.base_url).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_events_serialize_with_kind_tag() {
        let started = StreamEvent::Started {
            provider: "claude".into(),
            model: "claude-opus-5-5".into(),
            language: Some("Python".into()),
        };
        assert_eq!(
            serde_json::to_value(&started).unwrap(),
            serde_json::json!({
                "kind": "started",
                "provider": "claude",
                "model": "claude-opus-5-5",
                "language": "Python"
            })
        );
        assert_eq!(
            serde_json::to_value(StreamEvent::Done { truncated: true }).unwrap(),
            serde_json::json!({"kind": "done", "truncated": true})
        );
        assert_eq!(
            serde_json::to_value(StreamEvent::Cancelled).unwrap(),
            serde_json::json!({"kind": "cancelled"})
        );
    }

    #[test]
    fn errors_map_to_codes_and_indonesian_messages() {
        let auth = LlmError::Api {
            status: 401,
            kind: "authentication_error".into(),
            message: "invalid x-api-key".into(),
        };
        assert_eq!(auth.code(), "auth");
        assert!(auth.user_message().contains("API key ditolak"));

        let busy = LlmError::Api {
            status: 529,
            kind: "overloaded_error".into(),
            message: "Overloaded".into(),
        };
        assert!(busy.user_message().contains("sibuk"));

        let missing = LlmError::ModelNotFound {
            provider: "Ollama".into(),
            model: "qwen2.5-coder:7b".into(),
        };
        assert!(missing
            .user_message()
            .contains("ollama pull qwen2.5-coder:7b"));

        assert_eq!(LlmError::Cancelled.to_event(), StreamEvent::Cancelled);
        let event = LlmError::MissingKey {
            provider: Provider::Openai,
        }
        .to_event();
        match event {
            StreamEvent::Error { code, message } => {
                assert_eq!(code, "missing_key");
                assert!(message.contains("OPENAI_API_KEY"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }

        let lm_studio = LlmError::Unreachable {
            provider: "server OpenAI-compatible".into(),
            url: "http://localhost:1234/v1".into(),
        };
        assert!(!lm_studio.user_message().contains("ollama"));
    }

    #[test]
    fn local_urls_skip_the_proxy() {
        assert!(is_local("http://localhost:1234/v1"));
        assert!(is_local("http://127.0.0.1:11434"));
        assert!(is_local("http://[::1]:8080/v1"));
        assert!(!is_local("https://openrouter.ai/api/v1"));
        assert!(!is_local("https://localhost.example.com/v1"));
    }

    #[tokio::test]
    async fn missing_key_is_reported_before_any_request() {
        let target = Target {
            provider: Provider::Openai,
            base_url: "https://api.openai.com/v1".into(),
            model: "m".into(),
            api_key: None,
            effort: Effort::Medium,
        };
        let err = explain(
            &target,
            "s".into(),
            "u".into(),
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(
            err,
            LlmError::MissingKey {
                provider: Provider::Openai
            }
        );
    }
}

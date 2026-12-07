//! Talking to the model: prompt building, streaming parsers and providers.

pub mod claude;
pub mod ollama;
pub mod prompt;
pub mod stream;

#[cfg(test)]
mod mock_server;

use serde::Serialize;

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
    #[error("missing API key")]
    MissingKey,
    #[error("network error: {0}")]
    Network(String),
    #[error("API error {status} ({kind}): {message}")]
    Api {
        status: u16,
        kind: String,
        message: String,
    },
    #[error("request refused (category {category:?})")]
    Refused { category: Option<String> },
    #[error("Ollama is not reachable at {url}")]
    OllamaUnavailable { url: String },
    #[error("Ollama model {model} not found")]
    ModelNotFound { model: String },
    #[error("stream error: {0}")]
    Stream(String),
    #[error("cancelled")]
    Cancelled,
}

impl LlmError {
    /// Short stable code for the UI.
    pub fn code(&self) -> &'static str {
        match self {
            LlmError::MissingKey => "missing_key",
            LlmError::Network(_) => "network",
            LlmError::Api { status: 401, .. } => "auth",
            LlmError::Api { status: 429, .. } => "rate_limit",
            LlmError::Api { .. } => "api",
            LlmError::Refused { .. } => "refusal",
            LlmError::OllamaUnavailable { .. } => "ollama_unavailable",
            LlmError::ModelNotFound { .. } => "model_not_found",
            LlmError::Stream(_) => "stream",
            LlmError::Cancelled => "cancelled",
        }
    }

    /// A message in plain Indonesian for the UI.
    pub fn user_message(&self) -> String {
        match self {
            LlmError::MissingKey => format!(
                "API key Claude belum diisi. Buka Pengaturan lalu tempel key dari Claude Console, atau isi variabel lingkungan {}.",
                crate::secrets::ENV_VAR
            ),
            LlmError::Network(detail) => {
                format!("Tidak bisa terhubung ke server Claude. Cek koneksi internet. ({detail})")
            }
            LlmError::Api { status, kind, message } => match (*status, kind.as_str()) {
                (401, _) => "API key ditolak. Cek lagi key di Pengaturan.".into(),
                (403, _) => format!("Akses ditolak oleh server: {message}"),
                (404, _) => format!("Model tidak ditemukan. Cek nama model di Pengaturan. ({message})"),
                (429, _) => "Batas pemakaian API tercapai. Tunggu sebentar lalu coba lagi.".into(),
                (_, "overloaded_error") | (529, _) => {
                    "Server Claude sedang sibuk. Coba lagi sebentar lagi.".into()
                }
                (400, _) => format!("Permintaan ditolak server: {message}"),
                _ => format!("Server mengembalikan error {status}: {message}"),
            },
            LlmError::Refused { category } => match category {
                Some(cat) => format!(
                    "Model menolak menjelaskan kode ini (kategori: {cat}). Coba potongan kode lain atau pakai Ollama."
                ),
                None => "Model menolak menjelaskan kode ini. Coba potongan kode lain atau pakai Ollama."
                    .into(),
            },
            LlmError::OllamaUnavailable { url } => format!(
                "Ollama tidak bisa dihubungi di {url}. Pastikan Ollama sudah jalan (buka aplikasi Ollama atau jalankan `ollama serve`)."
            ),
            LlmError::ModelNotFound { model } => format!(
                "Model Ollama \"{model}\" belum diunduh. Jalankan `ollama pull {model}` dulu, atau pilih model lain di Pengaturan."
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
            model: "qwen2.5-coder:7b".into(),
        };
        assert!(missing
            .user_message()
            .contains("ollama pull qwen2.5-coder:7b"));

        assert_eq!(LlmError::Cancelled.to_event(), StreamEvent::Cancelled);
        assert!(matches!(
            LlmError::MissingKey.to_event(),
            StreamEvent::Error { code, .. } if code == "missing_key"
        ));
    }
}

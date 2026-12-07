//! User settings, stored as `settings.json` in the app config folder.
//!
//! API keys are never stored here. See `secrets.rs`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.json";
pub const DEFAULT_CLAUDE_MODEL: &str = "claude-opus-5-5";
pub const DEFAULT_OPENAI_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";
pub const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5-coder:7b";
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+E";

/// Which service answers. Each one has its own model, address and key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Anthropic Claude (Messages API).
    #[default]
    Claude,
    /// OpenAI (Chat Completions API).
    Openai,
    /// Google Gemini API.
    Gemini,
    /// Any OpenAI-compatible server: OpenRouter, Groq, LM Studio, vLLM, …
    Compatible,
    /// Ollama on this computer, through its own API.
    Ollama,
}

impl Provider {
    pub const ALL: [Provider; 5] = [
        Provider::Claude,
        Provider::Openai,
        Provider::Gemini,
        Provider::Compatible,
        Provider::Ollama,
    ];

    /// Name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Openai => "OpenAI",
            Provider::Gemini => "Gemini",
            Provider::Compatible => "server OpenAI-compatible",
            Provider::Ollama => "Ollama",
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Openai => "openai",
            Provider::Gemini => "gemini",
            Provider::Compatible => "compatible",
            Provider::Ollama => "ollama",
        }
    }

    /// Whether the provider needs an API key at all.
    pub fn needs_key(self) -> bool {
        matches!(self, Provider::Claude | Provider::Openai | Provider::Gemini)
    }

    /// Whether the provider can take a key (optional for compatible servers).
    pub fn takes_key(self) -> bool {
        self != Provider::Ollama
    }
}

/// How detailed the explanation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// "Pemula": every line, analogies, many example values.
    #[default]
    Beginner,
    /// "Ringkas": one sentence per line, trivial lines skipped.
    Concise,
}

/// Claude `output_config.effort`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    #[default]
    Medium,
    High,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

/// Where and what to call for one provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub provider: Provider,
    pub base_url: String,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub provider: Provider,
    pub claude_model: String,
    pub effort: Effort,
    pub openai_url: String,
    pub openai_model: String,
    pub gemini_url: String,
    pub gemini_model: String,
    /// Base URL of an OpenAI-compatible server, ending in `/v1` or similar.
    pub compatible_url: String,
    pub compatible_model: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub level: Level,
    pub hotkey: String,
    pub always_on_top: bool,
    /// Put the previous clipboard content back after reading the selection.
    pub restore_clipboard: bool,
    /// Move the window next to the mouse cursor when the hotkey fires.
    pub follow_cursor: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: Provider::Claude,
            claude_model: DEFAULT_CLAUDE_MODEL.to_string(),
            effort: Effort::Medium,
            openai_url: DEFAULT_OPENAI_URL.to_string(),
            // No default model for OpenAI, Gemini and compatible servers:
            // names change often, so the user picks one from the list the
            // provider returns.
            openai_model: String::new(),
            gemini_url: DEFAULT_GEMINI_URL.to_string(),
            gemini_model: String::new(),
            compatible_url: String::new(),
            compatible_model: String::new(),
            ollama_url: DEFAULT_OLLAMA_URL.to_string(),
            ollama_model: DEFAULT_OLLAMA_MODEL.to_string(),
            level: Level::Beginner,
            hotkey: DEFAULT_HOTKEY.to_string(),
            always_on_top: true,
            restore_clipboard: true,
            follow_cursor: true,
        }
    }
}

fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

impl Settings {
    /// Trim text fields and fill empty ones with defaults.
    pub fn normalized(mut self) -> Self {
        let defaults = Settings::default();
        let fill = |value: &str, fallback: &str| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                fallback.to_string()
            } else {
                trimmed.to_string()
            }
        };
        let url =
            |value: &str, fallback: &str| fill(value, fallback).trim_end_matches('/').to_string();
        self.claude_model = fill(&self.claude_model, &defaults.claude_model);
        self.openai_url = url(&self.openai_url, &defaults.openai_url);
        self.openai_model = self.openai_model.trim().to_string();
        self.gemini_url = url(&self.gemini_url, &defaults.gemini_url);
        // Gemini lists models as "models/<name>"; keep only the name.
        self.gemini_model = self
            .gemini_model
            .trim()
            .trim_start_matches("models/")
            .to_string();
        self.compatible_url = url(&self.compatible_url, "");
        self.compatible_model = self.compatible_model.trim().to_string();
        self.ollama_url = url(&self.ollama_url, &defaults.ollama_url);
        self.ollama_model = fill(&self.ollama_model, &defaults.ollama_model);
        self.hotkey = fill(&self.hotkey, &defaults.hotkey);
        self
    }

    /// Address and model for a provider.
    pub fn endpoint(&self, provider: Provider) -> Endpoint {
        let (base_url, model) = match provider {
            Provider::Claude => (String::new(), &self.claude_model),
            Provider::Openai => (self.openai_url.clone(), &self.openai_model),
            Provider::Gemini => (self.gemini_url.clone(), &self.gemini_model),
            Provider::Compatible => (self.compatible_url.clone(), &self.compatible_model),
            Provider::Ollama => (self.ollama_url.clone(), &self.ollama_model),
        };
        Endpoint {
            provider,
            base_url,
            model: model.clone(),
        }
    }

    /// Check values that would make a request fail later.
    /// Messages are in Indonesian because they are shown in the UI.
    pub fn validate(&self) -> Result<(), String> {
        let urls = [
            ("OpenAI", &self.openai_url),
            ("Gemini", &self.gemini_url),
            ("server OpenAI-compatible", &self.compatible_url),
            ("Ollama", &self.ollama_url),
        ];
        for (name, url) in urls {
            if !url.is_empty() && !is_http_url(url) {
                return Err(format!("Alamat {name} harus diawali http:// atau https://"));
            }
        }
        let models = [
            ("Claude", &self.claude_model),
            ("OpenAI", &self.openai_model),
            ("Gemini", &self.gemini_model),
            ("server OpenAI-compatible", &self.compatible_model),
            ("Ollama", &self.ollama_model),
        ];
        for (name, model) in models {
            if model.chars().any(char::is_whitespace) {
                return Err(format!("Nama model {name} tidak boleh mengandung spasi."));
            }
        }
        Ok(())
    }

    /// Check that the chosen provider has what a request needs.
    pub fn ready_for(&self, provider: Provider) -> Result<Endpoint, String> {
        let endpoint = self.endpoint(provider);
        if provider == Provider::Compatible && endpoint.base_url.is_empty() {
            return Err("Isi dulu alamat server OpenAI-compatible di Pengaturan (contoh: http://localhost:1234/v1).".into());
        }
        if endpoint.model.is_empty() {
            return Err(format!(
                "Pilih dulu model {} di Pengaturan.",
                provider.label()
            ));
        }
        Ok(endpoint)
    }
}

pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SETTINGS_FILE)
}

/// Load settings. A missing file gives the defaults. A broken file is kept
/// as `settings.json.bak` and the defaults are used, so the app still starts.
pub fn load(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(settings) => settings.normalized(),
            Err(err) => {
                log::warn!("settings file is invalid ({err}), using defaults");
                let _ = fs::rename(path, path.with_extension("json.bak"));
                Settings::default()
            }
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => Settings::default(),
        Err(err) => {
            log::warn!("cannot read settings ({err}), using defaults");
            Settings::default()
        }
    }
}

/// Save settings atomically: write a temp file, then rename it.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let s = Settings::default();
        assert_eq!(s.provider, Provider::Claude);
        assert_eq!(s.claude_model, "claude-opus-5-5");
        assert_eq!(s.hotkey, "Ctrl+Alt+E");
        assert_eq!(s.level, Level::Beginner);
        assert!(s.always_on_top);
        assert!(s.restore_clipboard);
        assert!(s.validate().is_ok());
    }

    #[test]
    fn serializes_with_camel_case_and_lowercase_enums() {
        let json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(json["provider"], "claude");
        assert_eq!(json["claudeModel"], "claude-opus-5-5");
        assert_eq!(json["level"], "beginner");
        assert_eq!(json["effort"], "medium");
        assert_eq!(json["alwaysOnTop"], true);
    }

    #[test]
    fn missing_fields_use_defaults_and_unknown_fields_are_ignored() {
        let s: Settings =
            serde_json::from_str(r#"{"provider":"ollama","somethingNew":1}"#).unwrap();
        assert_eq!(s.provider, Provider::Ollama);
        assert_eq!(s.ollama_url, DEFAULT_OLLAMA_URL);
        assert_eq!(s.hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn normalized_trims_and_fills_empty_values() {
        let s = Settings {
            claude_model: "  ".into(),
            ollama_url: " http://127.0.0.1:11434/ ".into(),
            ollama_model: " llama3.2 ".into(),
            hotkey: String::new(),
            ..Settings::default()
        }
        .normalized();
        assert_eq!(s.claude_model, DEFAULT_CLAUDE_MODEL);
        assert_eq!(s.ollama_url, "http://127.0.0.1:11434");
        assert_eq!(s.ollama_model, "llama3.2");
        assert_eq!(s.hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn validate_rejects_bad_url_and_model_names() {
        let bad_url = Settings {
            ollama_url: "localhost:11434".into(),
            ..Settings::default()
        };
        assert!(bad_url.validate().is_err());

        let bad_model = Settings {
            claude_model: "claude opus".into(),
            ..Settings::default()
        };
        assert!(bad_model.validate().is_err());

        let bad_compatible = Settings {
            compatible_url: "localhost:1234/v1".into(),
            ..Settings::default()
        };
        assert!(bad_compatible
            .validate()
            .unwrap_err()
            .contains("OpenAI-compatible"));
    }

    #[test]
    fn providers_have_their_own_endpoint_and_model() {
        let s = Settings {
            openai_model: "model-a".into(),
            compatible_url: "http://localhost:1234/v1".into(),
            compatible_model: "local-model".into(),
            ..Settings::default()
        };
        assert_eq!(s.endpoint(Provider::Openai).base_url, DEFAULT_OPENAI_URL);
        assert_eq!(s.endpoint(Provider::Openai).model, "model-a");
        assert_eq!(s.endpoint(Provider::Ollama).model, DEFAULT_OLLAMA_MODEL);
        assert!(s.ready_for(Provider::Compatible).is_ok());
        assert!(s.ready_for(Provider::Claude).is_ok());
        let err = s.ready_for(Provider::Gemini).unwrap_err();
        assert!(err.contains("Gemini"), "{err}");
        let empty = Settings::default();
        assert!(empty
            .ready_for(Provider::Compatible)
            .unwrap_err()
            .contains("alamat"));
    }

    #[test]
    fn provider_ids_match_serde_names() {
        for p in Provider::ALL {
            assert_eq!(serde_json::to_value(p).unwrap(), p.id());
        }
        assert!(Provider::Claude.needs_key());
        assert!(!Provider::Compatible.needs_key());
        assert!(Provider::Compatible.takes_key());
        assert!(!Provider::Ollama.takes_key());
    }

    #[test]
    fn gemini_model_prefix_is_removed() {
        let s = Settings {
            gemini_model: " models/some-model ".into(),
            compatible_url: "http://localhost:1234/v1/".into(),
            ..Settings::default()
        }
        .normalized();
        assert_eq!(s.gemini_model, "some-model");
        assert_eq!(s.compatible_url, "http://localhost:1234/v1");
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(&dir.path().join("nested"));
        let s = Settings {
            provider: Provider::Ollama,
            level: Level::Concise,
            effort: Effort::High,
            hotkey: "Ctrl+Shift+Space".into(),
            ..Settings::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("nope.json")), Settings::default());
    }

    #[test]
    fn broken_file_is_backed_up_and_defaults_are_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path), Settings::default());
        assert!(path.with_extension("json.bak").exists());
        assert!(!path.exists());
    }
}

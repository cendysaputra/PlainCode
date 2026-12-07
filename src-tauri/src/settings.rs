//! User settings, stored as `settings.json` in the app config folder.
//!
//! The API key is never stored here. See `secrets.rs`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.json";
pub const DEFAULT_CLAUDE_MODEL: &str = "claude-opus-5-5";
pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";
pub const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5-coder:7b";
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+E";

/// Which model answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
    Ollama,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub provider: Provider,
    pub claude_model: String,
    pub effort: Effort,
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
        self.claude_model = fill(&self.claude_model, &defaults.claude_model);
        self.ollama_model = fill(&self.ollama_model, &defaults.ollama_model);
        self.hotkey = fill(&self.hotkey, &defaults.hotkey);
        self.ollama_url = fill(&self.ollama_url, &defaults.ollama_url)
            .trim_end_matches('/')
            .to_string();
        self
    }

    /// Check values that would make a request fail later.
    /// Messages are in Indonesian because they are shown in the UI.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.ollama_url.starts_with("http://") || self.ollama_url.starts_with("https://")) {
            return Err("Alamat Ollama harus diawali http:// atau https://".into());
        }
        if self.claude_model.chars().any(char::is_whitespace) {
            return Err("Nama model Claude tidak boleh mengandung spasi.".into());
        }
        if self.ollama_model.chars().any(char::is_whitespace) {
            return Err("Nama model Ollama tidak boleh mengandung spasi.".into());
        }
        Ok(())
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

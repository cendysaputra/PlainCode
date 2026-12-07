//! Commands the web view can call, and the state they share.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::llm::{self, prompt, CancellationToken, Chunk, StreamEvent, Target};
use crate::settings::{self, Level, Provider, Settings};
use crate::{hotkey, lang, secrets, tray, window};

pub const CAPTURED_EVENT: &str = "plaincode://captured";
pub const NOTHING_SELECTED_EVENT: &str = "plaincode://nothing-selected";
pub const CAPTURE_FAILED_EVENT: &str = "plaincode://capture-failed";
pub const EXPLAIN_AGAIN_EVENT: &str = "plaincode://explain-again";

/// Code picked up by the hotkey.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Captured {
    pub code: String,
    pub language: Option<String>,
    pub lines: usize,
}

impl Captured {
    pub fn new(code: String) -> Self {
        let language = lang::guess(&code).map(str::to_string);
        let lines = code.lines().count();
        Captured {
            code,
            language,
            lines,
        }
    }
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub settings_path: PathBuf,
    /// The explanation that is running, if any, with its run number.
    pub running: Mutex<Option<(u64, CancellationToken)>>,
    next_run: AtomicU64,
    pub last_capture: Mutex<Option<Captured>>,
    /// Why the shortcut could not be registered at startup, if it failed.
    pub hotkey_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(settings_path: PathBuf) -> Self {
        let settings = settings::load(&settings_path);
        AppState {
            settings: Mutex::new(settings),
            settings_path,
            running: Mutex::new(None),
            next_run: AtomicU64::new(1),
            last_capture: Mutex::new(None),
            hotkey_error: Mutex::new(None),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().expect("settings lock").clone()
    }

    /// Start a run, cancelling the one before it.
    fn start_run(&self) -> (u64, CancellationToken) {
        let id = self.next_run.fetch_add(1, Ordering::Relaxed);
        let token = CancellationToken::new();
        if let Some((_, old)) = self
            .running
            .lock()
            .expect("run lock")
            .replace((id, token.clone()))
        {
            old.cancel();
        }
        (id, token)
    }

    /// Forget a finished run, unless a newer one already replaced it.
    fn end_run(&self, id: u64) {
        let mut running = self.running.lock().expect("run lock");
        if running.as_ref().is_some_and(|(current, _)| *current == id) {
            *running = None;
        }
    }

    pub fn cancel_running(&self) {
        if let Some((_, token)) = self.running.lock().expect("run lock").take() {
            token.cancel();
        }
    }
}

/// Build what the provider needs from settings and the stored key.
fn target(
    settings: &Settings,
    provider: Provider,
    base_url: Option<String>,
) -> Result<Target, String> {
    let mut endpoint = settings.endpoint(provider);
    if let Some(url) = base_url.map(|u| u.trim().trim_end_matches('/').to_string()) {
        if !url.is_empty() {
            endpoint.base_url = url;
        }
    }
    Ok(Target {
        provider,
        base_url: endpoint.base_url,
        model: endpoint.model,
        api_key: secrets::api_key(provider),
        effort: settings.effort,
    })
}

/// Stream an explanation of `code` into `on_event`.
#[tauri::command]
pub async fn explain(
    state: State<'_, AppState>,
    code: String,
    level: Option<Level>,
    on_event: Channel<StreamEvent>,
) -> Result<(), String> {
    let settings = state.settings();
    let provider = settings.provider;
    let send = |event: StreamEvent| {
        let _ = on_event.send(event);
    };

    let prepared = match prompt::prepare(&code) {
        Ok(code) => code,
        Err(e) => {
            send(StreamEvent::Error {
                code: "input".into(),
                message: e.to_string(),
            });
            return Ok(());
        }
    };
    let endpoint = match settings.ready_for(provider) {
        Ok(endpoint) => endpoint,
        Err(message) => {
            send(StreamEvent::Error {
                code: "settings".into(),
                message,
            });
            return Ok(());
        }
    };
    let target = target(&settings, provider, None)?;
    let language = lang::guess(&prepared);
    let system = prompt::system_prompt(level.unwrap_or(settings.level));
    let user = prompt::user_message(&prepared, language);

    send(StreamEvent::Started {
        provider: provider.label().to_string(),
        model: endpoint.model,
        language: language.map(str::to_string),
    });

    let (run, token) = state.start_run();
    let result = llm::explain(&target, system, user, &token, |chunk| match chunk {
        Chunk::Text(text) => send(StreamEvent::Text { text }),
        Chunk::Notice(message) => send(StreamEvent::Notice { message }),
    })
    .await;
    state.end_run(run);

    match result {
        Ok(outcome) => send(StreamEvent::Done {
            truncated: outcome.truncated,
        }),
        Err(e) => {
            if !matches!(e, llm::LlmError::Cancelled) {
                log::warn!("explain failed: {e}");
            }
            send(e.to_event());
        }
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_explain(state: State<'_, AppState>) {
    state.cancel_running();
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let new = settings.normalized();
    new.validate()?;
    let old = state.settings();
    if new.hotkey != old.hotkey {
        if let Err(e) = hotkey::register(&app, &new.hotkey) {
            // Put the old one back so the app keeps working.
            let _ = hotkey::register(&app, &old.hotkey);
            return Err(e);
        }
        tray::set_hotkey(&app, &new.hotkey);
        *state.hotkey_error.lock().expect("hotkey lock") = None;
    }
    if let Some(w) = window::main_window(&app) {
        let _ = w.set_always_on_top(new.always_on_top);
    }
    settings::save(&state.settings_path, &new)
        .map_err(|e| format!("Pengaturan gagal disimpan: {e}"))?;
    *state.settings.lock().expect("settings lock") = new.clone();
    Ok(new)
}

/// What the settings panel needs to know about each provider.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: Provider,
    pub label: &'static str,
    pub needs_key: bool,
    pub takes_key: bool,
    pub env_vars: &'static [&'static str],
    pub key: secrets::KeyStatus,
}

#[tauri::command]
pub fn providers() -> Vec<ProviderInfo> {
    Provider::ALL
        .iter()
        .map(|&p| ProviderInfo {
            id: p,
            label: p.label(),
            needs_key: p.needs_key(),
            takes_key: p.takes_key(),
            env_vars: secrets::env_vars(p),
            key: secrets::status(p),
        })
        .collect()
}

#[tauri::command]
pub fn save_api_key(provider: Provider, key: String) -> Result<secrets::KeyStatus, String> {
    secrets::store(provider, &key)
}

#[tauri::command]
pub fn delete_api_key(provider: Provider) -> Result<secrets::KeyStatus, String> {
    secrets::delete(provider)
}

/// Models offered by a provider. `base_url` lets the settings panel try an
/// address before saving it.
#[tauri::command]
pub async fn list_models(
    state: State<'_, AppState>,
    provider: Provider,
    base_url: Option<String>,
) -> Result<Vec<String>, String> {
    let settings = state.settings();
    let target = target(&settings, provider, base_url)?;
    if provider == Provider::Compatible && target.base_url.is_empty() {
        return Err("Isi dulu alamat servernya.".into());
    }
    llm::list_models(&target)
        .await
        .map_err(|e| e.user_message())
}

/// The last capture, for a web view that loaded after the event fired.
#[tauri::command]
pub fn take_last_capture(state: State<'_, AppState>) -> Option<Captured> {
    state.last_capture.lock().expect("capture lock").take()
}

/// Things the UI shows once when it starts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub version: &'static str,
    pub hotkey: String,
    pub hotkey_error: Option<String>,
}

#[tauri::command]
pub fn app_status(state: State<'_, AppState>) -> AppStatus {
    AppStatus {
        version: env!("CARGO_PKG_VERSION"),
        hotkey: state.settings().hotkey,
        hotkey_error: state.hotkey_error.lock().expect("hotkey lock").clone(),
    }
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    window::hide(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_counts_lines_and_guesses_language() {
        let c = Captured::new("def tambah(a, b):\n    return a + b\n\nprint(tambah(2, 3))".into());
        assert_eq!(c.lines, 4);
        assert_eq!(c.language.as_deref(), Some("Python"));
    }

    #[test]
    fn target_uses_override_url_and_settings_model() {
        let s = Settings {
            compatible_model: "local".into(),
            ..Settings::default()
        };
        let t = target(
            &s,
            Provider::Compatible,
            Some(" http://localhost:1234/v1/ ".into()),
        )
        .unwrap();
        assert_eq!(t.base_url, "http://localhost:1234/v1");
        assert_eq!(t.model, "local");
        let t = target(&s, Provider::Ollama, Some("  ".into())).unwrap();
        assert_eq!(t.base_url, settings::DEFAULT_OLLAMA_URL);
    }

    #[test]
    fn a_new_run_cancels_the_old_one() {
        let state = AppState::new(std::env::temp_dir().join("plaincode-test-none.json"));
        let (first_id, first) = state.start_run();
        let (second_id, second) = state.start_run();
        assert!(first.is_cancelled());
        assert!(!second.is_cancelled());
        // The old run ending late must not clear the new one.
        state.end_run(first_id);
        assert!(state.running.lock().unwrap().is_some());
        state.end_run(second_id);
        assert!(state.running.lock().unwrap().is_none());
        let (_, third) = state.start_run();
        state.cancel_running();
        assert!(third.is_cancelled());
    }
}

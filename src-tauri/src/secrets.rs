//! API keys, one per provider.
//!
//! Order of lookup:
//! 1. Windows Credential Manager (saved from the settings panel).
//! 2. The provider's environment variable, for example `OPENAI_API_KEY`.
//!
//! Keys never go into `settings.json`, logs or the web view. The UI only
//! sees a masked hint such as `sk-ant-…a1b2`.

use serde::Serialize;

use crate::settings::Provider;

#[cfg(windows)]
const SERVICE: &str = "PlainCode";

/// Environment variables checked for a provider's key, in order.
pub fn env_vars(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &["ANTHROPIC_API_KEY"],
        Provider::Openai => &["OPENAI_API_KEY"],
        Provider::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        Provider::Compatible => &["PLAINCODE_COMPATIBLE_API_KEY"],
        Provider::Ollama => &[],
    }
}

#[cfg(windows)]
fn account(provider: Provider) -> String {
    format!("{}-api-key", provider.id())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KeySource {
    Stored,
    Env,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub provider: Provider,
    pub source: KeySource,
    /// Masked key, for example `sk-ant-…a1b2`. Empty when missing.
    pub hint: String,
    /// The environment variable the key came from, or the one to use.
    pub env_var: String,
    /// Whether this build can save a key itself (Windows only).
    pub can_store: bool,
    /// Whether requests fail without a key.
    pub required: bool,
}

/// Show only the start and the last four characters of a key.
pub fn mask(key: &str) -> String {
    let key = key.trim();
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "•".repeat(chars.len().max(4));
    }
    let prefix: String = if key.starts_with("sk-ant-") {
        "sk-ant-".into()
    } else {
        chars[..3].iter().collect()
    };
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}…{tail}")
}

/// Check a key before saving it. Messages are shown in the UI.
pub fn validate(provider: Provider, key: &str) -> Result<String, String> {
    let key = key.trim();
    if !provider.takes_key() {
        return Err(format!("{} tidak memakai API key.", provider.label()));
    }
    if key.is_empty() {
        return Err("API key masih kosong.".into());
    }
    if key.chars().any(char::is_whitespace) {
        return Err("API key tidak boleh mengandung spasi.".into());
    }
    // Local OpenAI-compatible servers often accept any short token.
    if provider.needs_key() && key.len() < 20 {
        return Err(format!(
            "API key terlalu pendek. Salin ulang dari halaman API key {}.",
            provider.label()
        ));
    }
    Ok(key.to_string())
}

fn from_env(provider: Provider) -> Option<(String, &'static str)> {
    env_vars(provider).iter().find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(|v| (v, *name))
    })
}

#[cfg(windows)]
fn entry(provider: Provider) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, &account(provider)).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn from_store(provider: Provider) -> Option<String> {
    if !provider.takes_key() {
        return None;
    }
    match entry(provider).and_then(|e| e.get_password().map_err(|e| e.to_string())) {
        Ok(key) if !key.trim().is_empty() => Some(key.trim().to_string()),
        _ => None,
    }
}

#[cfg(not(windows))]
fn from_store(_provider: Provider) -> Option<String> {
    None
}

/// The key to use for a request, if any.
pub fn api_key(provider: Provider) -> Option<String> {
    from_store(provider).or_else(|| from_env(provider).map(|(key, _)| key))
}

pub fn status(provider: Provider) -> KeyStatus {
    let can_store = cfg!(windows) && provider.takes_key();
    let first_env = env_vars(provider).first().copied().unwrap_or_default();
    let (source, hint, env_var) = if let Some(key) = from_store(provider) {
        (KeySource::Stored, mask(&key), first_env)
    } else if let Some((key, name)) = from_env(provider) {
        (KeySource::Env, mask(&key), name)
    } else {
        (KeySource::Missing, String::new(), first_env)
    };
    KeyStatus {
        provider,
        source,
        hint,
        env_var: env_var.to_string(),
        can_store,
        required: provider.needs_key(),
    }
}

#[cfg(windows)]
pub fn store(provider: Provider, key: &str) -> Result<KeyStatus, String> {
    let key = validate(provider, key)?;
    entry(provider)?
        .set_password(&key)
        .map_err(|e| format!("Gagal menyimpan ke Credential Manager: {e}"))?;
    Ok(status(provider))
}

#[cfg(not(windows))]
pub fn store(provider: Provider, key: &str) -> Result<KeyStatus, String> {
    validate(provider, key)?;
    let env = env_vars(provider).first().copied().unwrap_or_default();
    Err(format!(
        "Menyimpan key hanya didukung di Windows. Di sistem ini pakai variabel lingkungan {env}."
    ))
}

#[cfg(windows)]
pub fn delete(provider: Provider) -> Result<KeyStatus, String> {
    if !provider.takes_key() {
        return Ok(status(provider));
    }
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(status(provider)),
        Err(e) => Err(format!("Gagal menghapus key: {e}")),
    }
}

#[cfg(not(windows))]
pub fn delete(provider: Provider) -> Result<KeyStatus, String> {
    Ok(status(provider))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_keeps_prefix_and_last_four() {
        assert_eq!(mask("sk-ant-api03-abcdefghijklmnop1234"), "sk-ant-…1234");
        assert_eq!(
            mask("  sk-ant-api03-abcdefghijklmnopWXYZ \n"),
            "sk-ant-…WXYZ"
        );
        assert_eq!(mask("abcdefghijklmno9876"), "abc…9876");
    }

    #[test]
    fn mask_hides_short_values_completely() {
        assert_eq!(mask("abc"), "••••");
        assert_eq!(mask("abcdefgh"), "••••••••");
    }

    #[test]
    fn validate_trims_and_rejects_bad_keys() {
        let claude = Provider::Claude;
        assert_eq!(
            validate(claude, "  sk-ant-api03-0123456789abcdef  ").unwrap(),
            "sk-ant-api03-0123456789abcdef"
        );
        assert!(validate(claude, "").is_err());
        assert!(validate(claude, "sk-ant- api03-0123456789abcdef").is_err());
        assert!(validate(claude, "short").is_err());
        // Local servers may take any token; Ollama takes none.
        assert_eq!(
            validate(Provider::Compatible, "lm-studio").unwrap(),
            "lm-studio"
        );
        assert!(validate(Provider::Ollama, "anything-long-enough-1234").is_err());
    }

    #[test]
    fn status_never_contains_the_full_key() {
        for provider in Provider::ALL {
            let s = status(provider);
            if let Some(key) = api_key(provider) {
                assert!(!s.hint.contains(&key));
            } else {
                assert_eq!(s.source, KeySource::Missing);
            }
        }
    }

    #[test]
    fn each_provider_has_its_own_env_var() {
        assert_eq!(env_vars(Provider::Claude), ["ANTHROPIC_API_KEY"]);
        assert_eq!(env_vars(Provider::Openai), ["OPENAI_API_KEY"]);
        assert_eq!(env_vars(Provider::Gemini)[0], "GEMINI_API_KEY");
        assert!(env_vars(Provider::Ollama).is_empty());
        assert_eq!(status(Provider::Openai).env_var, "OPENAI_API_KEY");
        assert!(!status(Provider::Compatible).required);
    }
}

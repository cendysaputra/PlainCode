//! The Anthropic API key.
//!
//! Order of lookup:
//! 1. Windows Credential Manager (saved from the settings panel).
//! 2. The `ANTHROPIC_API_KEY` environment variable.
//!
//! The key never goes into `settings.json`, logs or the web view. The UI only
//! sees a masked hint such as `sk-ant-…a1b2`.

use serde::Serialize;

pub const ENV_VAR: &str = "ANTHROPIC_API_KEY";
#[cfg(windows)]
const SERVICE: &str = "PlainCode";
#[cfg(windows)]
const ACCOUNT: &str = "anthropic-api-key";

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
    pub source: KeySource,
    /// Masked key, for example `sk-ant-…a1b2`. Empty when missing.
    pub hint: String,
    /// Whether this build can save a key itself (Windows only).
    pub can_store: bool,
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
pub fn validate(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("API key masih kosong.".into());
    }
    if key.chars().any(char::is_whitespace) {
        return Err("API key tidak boleh mengandung spasi.".into());
    }
    if key.len() < 20 {
        return Err("API key terlalu pendek. Salin ulang dari Claude Console.".into());
    }
    Ok(key.to_string())
}

fn from_env() -> Option<String> {
    std::env::var(ENV_VAR)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

#[cfg(windows)]
fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn from_store() -> Option<String> {
    match entry().and_then(|e| e.get_password().map_err(|e| e.to_string())) {
        Ok(key) if !key.trim().is_empty() => Some(key.trim().to_string()),
        _ => None,
    }
}

#[cfg(not(windows))]
fn from_store() -> Option<String> {
    None
}

/// The key to use for a request, if any.
pub fn api_key() -> Option<String> {
    from_store().or_else(from_env)
}

pub fn status() -> KeyStatus {
    let can_store = cfg!(windows);
    if let Some(key) = from_store() {
        KeyStatus {
            source: KeySource::Stored,
            hint: mask(&key),
            can_store,
        }
    } else if let Some(key) = from_env() {
        KeyStatus {
            source: KeySource::Env,
            hint: mask(&key),
            can_store,
        }
    } else {
        KeyStatus {
            source: KeySource::Missing,
            hint: String::new(),
            can_store,
        }
    }
}

#[cfg(windows)]
pub fn store(key: &str) -> Result<KeyStatus, String> {
    let key = validate(key)?;
    entry()?
        .set_password(&key)
        .map_err(|e| format!("Gagal menyimpan ke Credential Manager: {e}"))?;
    Ok(status())
}

#[cfg(not(windows))]
pub fn store(key: &str) -> Result<KeyStatus, String> {
    validate(key)?;
    Err(format!(
        "Menyimpan key hanya didukung di Windows. Di sistem ini pakai variabel lingkungan {ENV_VAR}."
    ))
}

#[cfg(windows)]
pub fn delete() -> Result<KeyStatus, String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(status()),
        Err(e) => Err(format!("Gagal menghapus key: {e}")),
    }
}

#[cfg(not(windows))]
pub fn delete() -> Result<KeyStatus, String> {
    Ok(status())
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
        assert_eq!(
            validate("  sk-ant-api03-0123456789abcdef  ").unwrap(),
            "sk-ant-api03-0123456789abcdef"
        );
        assert!(validate("").is_err());
        assert!(validate("sk-ant- api03-0123456789abcdef").is_err());
        assert!(validate("short").is_err());
    }

    #[test]
    fn status_never_contains_the_full_key() {
        let s = status();
        if let Some(key) = api_key() {
            assert!(!s.hint.contains(&key));
        } else {
            assert_eq!(s.source, KeySource::Missing);
        }
    }
}

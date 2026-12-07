//! Builds the Indonesian prompt for both providers.

use crate::settings::Level;
use std::fmt;

/// Longest snippet we explain in one go. Longer code is refused with a clear
/// message rather than silently cut.
pub const MAX_LINES: usize = 300;
pub const MAX_CHARS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptError {
    Empty,
    TooManyLines { lines: usize },
    TooLong { chars: usize },
}

impl fmt::Display for PromptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PromptError::Empty => write!(
                f,
                "Belum ada kode. Pilih kode di aplikasi lain lalu tekan hotkey, atau tempel kodenya di kotak kode."
            ),
            PromptError::TooManyLines { lines } => write!(
                f,
                "Kodenya {lines} baris, kepanjangan. Pilih maksimal {MAX_LINES} baris supaya penjelasannya tetap jelas."
            ),
            PromptError::TooLong { chars } => write!(
                f,
                "Kodenya {chars} karakter, kepanjangan. Pilih maksimal {MAX_CHARS} karakter."
            ),
        }
    }
}

impl std::error::Error for PromptError {}

const BASE_SYSTEM: &str = r#"Kamu adalah PlainCode, guru pemrograman yang sabar. Tugasmu menjelaskan potongan kode kepada orang Indonesia yang sedang belajar, memakai bahasa Indonesia sehari-hari yang santai tapi tepat.

Aturan:
- Jelaskan baris per baris, urut dari atas. Baris yang sangat berkaitan (misalnya isi objek atau array pendek) boleh digabung jadi satu bagian.
- Pakai kata-kata sederhana. Kalau perlu istilah teknis (misalnya fungsi, variabel, array, loop), jelaskan artinya saat pertama kali muncul.
- Beri contoh nilai nyata kalau membantu, misalnya "kalau `harga = 10000` dan `qty = 3`, maka `total` jadi `30000`".
- Jangan mengarang perilaku yang tidak ada di kode. Kalau sesuatu bergantung pada kode lain yang tidak terlihat, katakan terus terang.
- Nomor baris dan tanda `|` di depan kode hanya penanda dari PlainCode, bukan bagian dari kode. Saat menyalin baris, salin tanpa nomornya.
- Jangan menulis ulang atau memperbaiki seluruh kode. Kalau ada bug atau risiko, sebut singkat di bagian Catatan.
- Kalau teks yang diberikan ternyata bukan kode, jelaskan singkat apa isinya.

Format jawaban (Markdown):
**Ringkasan:** satu atau dua kalimat tentang apa yang dilakukan kode ini secara keseluruhan.

Lalu untuk setiap baris atau kelompok baris:
### Baris N (atau Baris N–M untuk kelompok)
```bahasa
baris kodenya, disalin persis
```
Penjelasan 1 sampai 3 kalimat.
> Contoh: contoh nilai nyata, hanya kalau membantu.

Tambahkan bagian `### Catatan` di akhir hanya kalau ada bug, risiko, atau tips penting."#;

const BEGINNER: &str = r#"Level: Pemula.
Anggap pembaca baru mulai belajar pemrograman. Jelaskan setiap baris kecuali baris kosong. Pakai analogi sehari-hari kalau membantu (misalnya variabel seperti kotak berlabel). Beri contoh nilai di sebagian besar baris."#;

const CONCISE: &str = r#"Level: Ringkas.
Pembaca sudah paham dasar pemrograman. Tulis satu kalimat per bagian. Lewati baris yang sepele seperti kurung tutup, baris kosong, atau import yang jelas. Contoh nilai hanya untuk baris yang logikanya tidak langsung kelihatan."#;

pub fn system_prompt(level: Level) -> String {
    let level_text = match level {
        Level::Beginner => BEGINNER,
        Level::Concise => CONCISE,
    };
    format!("{BASE_SYSTEM}\n\n{level_text}")
}

/// Clean up a selection: unify line endings, drop blank lines at the start
/// and end, and remove the indentation that every line shares.
pub fn normalize_code(code: &str) -> String {
    let unified = code.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = unified.lines().map(|l| l.trim_end()).collect();
    let first = lines.iter().position(|l| !l.is_empty());
    let last = lines.iter().rposition(|l| !l.is_empty());
    let (Some(first), Some(last)) = (first, last) else {
        return String::new();
    };
    let lines = &lines[first..=last];
    // The longest whitespace prefix that every non-empty line starts with.
    // Compared as text, so mixed tabs and spaces are never cut wrongly.
    let mut shared: Option<&str> = None;
    for line in lines.iter().filter(|l| !l.is_empty()) {
        let lead = &line[..line.len() - line.trim_start().len()];
        shared = Some(match shared {
            None => lead,
            Some(prev) => {
                let common: usize = prev
                    .char_indices()
                    .zip(lead.chars())
                    .take_while(|((_, a), b)| a == b)
                    .map(|((_, a), _)| a.len_utf8())
                    .sum();
                &prev[..common]
            }
        });
    }
    let shared = shared.unwrap_or("");
    lines
        .iter()
        .map(|l| l.strip_prefix(shared).unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A Markdown fence longer than any run of backticks inside the code.
pub fn fence_for(code: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in code.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

/// Check the limits and return the normalized code.
pub fn prepare(code: &str) -> Result<String, PromptError> {
    let code = normalize_code(code);
    if code.is_empty() {
        return Err(PromptError::Empty);
    }
    let lines = code.lines().count();
    if lines > MAX_LINES {
        return Err(PromptError::TooManyLines { lines });
    }
    let chars = code.chars().count();
    if chars > MAX_CHARS {
        return Err(PromptError::TooLong { chars });
    }
    Ok(code)
}

/// The user message: language hint, line count and numbered code.
/// `code` must already have gone through [`prepare`].
pub fn user_message(code: &str, language: Option<&str>) -> String {
    let lines: Vec<&str> = code.lines().collect();
    let width = lines.len().to_string().len();
    let numbered = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if line.is_empty() {
                format!("{:>width$} |", i + 1)
            } else {
                format!("{:>width$} | {line}", i + 1)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let language_line = match language {
        Some(lang) => format!("Bahasa pemrograman: {lang} (tebakan otomatis, bisa salah)"),
        None => "Bahasa pemrograman: belum diketahui, tebak dari kodenya".to_string(),
    };
    let fence = fence_for(code);
    format!(
        "{language_line}\nJumlah baris: {count}\n\nJelaskan kode berikut:\n{fence}text\n{numbered}\n{fence}",
        count = lines.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_prompt_differs_by_level() {
        let beginner = system_prompt(Level::Beginner);
        let concise = system_prompt(Level::Concise);
        assert!(beginner.contains("Level: Pemula"));
        assert!(concise.contains("Level: Ringkas"));
        assert!(beginner.contains("**Ringkasan:**"));
        assert!(concise.contains("### Baris N"));
        assert_ne!(beginner, concise);
    }

    #[test]
    fn normalize_removes_shared_indent_and_blank_edges() {
        let code = "\r\n\n    if x:\r\n        y = 1\r\n\n    z = 2   \n\n";
        assert_eq!(normalize_code(code), "if x:\n    y = 1\n\nz = 2");
    }

    #[test]
    fn normalize_keeps_tabs_when_not_shared() {
        assert_eq!(normalize_code("a\n\tb"), "a\n\tb");
    }

    #[test]
    fn normalize_handles_mixed_and_unicode_indentation() {
        assert_eq!(normalize_code("\t  a\n\t    b"), "a\n  b");
        assert_eq!(normalize_code("\u{3000}a\n  b"), "\u{3000}a\n  b");
    }

    #[test]
    fn normalize_blank_input_is_empty() {
        assert_eq!(normalize_code(" \n\t\n"), "");
    }

    #[test]
    fn fence_is_longer_than_backticks_in_code() {
        assert_eq!(fence_for("x = 1"), "```");
        assert_eq!(fence_for("s = `a`"), "```");
        assert_eq!(fence_for("md = '```js'"), "````");
        assert_eq!(fence_for("````"), "`````");
    }

    #[test]
    fn prepare_rejects_empty_and_long_code() {
        assert_eq!(prepare("  \n "), Err(PromptError::Empty));
        let many = "x = 1\n".repeat(MAX_LINES + 1);
        assert_eq!(
            prepare(&many),
            Err(PromptError::TooManyLines {
                lines: MAX_LINES + 1
            })
        );
        let wide = "x".repeat(MAX_CHARS + 1);
        assert_eq!(
            prepare(&wide),
            Err(PromptError::TooLong {
                chars: MAX_CHARS + 1
            })
        );
        assert!(prepare(&"x = 1\n".repeat(MAX_LINES)).is_ok());
    }

    #[test]
    fn errors_are_indonesian_and_mention_limits() {
        let msg = PromptError::TooManyLines { lines: 400 }.to_string();
        assert!(msg.contains("400 baris"));
        assert!(msg.contains("300"));
    }

    #[test]
    fn user_message_numbers_lines_with_padding() {
        let code: String = (1..=10)
            .map(|i| format!("x{i} = {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let msg = user_message(&code, Some("Python"));
        assert!(msg.starts_with("Bahasa pemrograman: Python"));
        assert!(msg.contains("Jumlah baris: 10"));
        assert!(msg.contains("\n 1 | x1 = 1\n"));
        assert!(msg.contains("\n10 | x10 = 10\n"));
        assert!(msg.ends_with("```"));
    }

    #[test]
    fn user_message_handles_blank_lines_and_unknown_language() {
        let msg = user_message("a = 1\n\nb = 2", None);
        assert!(msg.contains("belum diketahui"));
        assert!(msg.contains("1 | a = 1\n2 |\n3 | b = 2"));
    }

    #[test]
    fn user_message_fence_survives_backticks() {
        let msg = user_message("s = '```'", None);
        assert!(msg.contains("````text\n"));
        assert!(msg.ends_with("````"));
    }
}

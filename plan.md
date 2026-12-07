# PlainCode plan

PlainCode is a small floating window for Windows. You select code in any app,
press a global hotkey, and PlainCode explains that code line by line in plain
Indonesian, with concrete example values, so someone who is still learning can
follow what each line does.

## Goals

- **One hotkey, zero copy-paste.** Select code anywhere (VS Code, a browser, a
  PDF, Notepad), press `Ctrl+Alt+E`, read the explanation.
- **Plain Indonesian.** Everyday words, short sentences, technical terms
  explained the first time they appear.
- **Line by line, with example values.** Every line (or a small group of lines
  that belong together) gets its own explanation and, where it helps, a worked
  example such as "kalau `x = 3`, hasilnya `6`".
- **Two levels.** *Pemula* (beginner, with analogies) and *Ringkas* (concise,
  one sentence per line, trivial lines skipped).
- **Any AI provider.** Not tied to one company. Pick Claude, OpenAI, Gemini,
  any OpenAI-compatible server (OpenRouter, Groq, LM Studio, vLLM, …) or a
  local model through Ollama. Each one has its own model, address and key.
- **Online or offline.** A hosted API, or a local model (Ollama, LM Studio)
  when there is no internet or the code must not leave the machine.
- **Stays out of the way.** Always on top, small, lives in the tray, hides with
  `Esc`.

## Non-goals (for v0.1)

- Editing or fixing code. PlainCode only explains.
- Explaining whole repositories or files over a few hundred lines.
- macOS and Linux packaging. The code builds there for development, but the
  selection capture and installer target Windows.

## Architecture

```
┌──────────────────────── Tauri app ─────────────────────────┐
│ Rust backend (src-tauri)                                   │
│  hotkey.rs     global shortcut, re-registered on change    │
│  selection.rs  wait for keys up, send Ctrl+C, read the     │
│                clipboard, restore the old clipboard        │
│  window.rs     place the window next to the mouse cursor   │
│  tray.rs       tray icon and menu                          │
│  settings.rs   settings.json in the app config folder      │
│  secrets.rs    one API key per provider, Credential Manager│
│                or the provider's environment variable      │
│  lang.rs       guess the programming language              │
│  llm/mod.rs    explain() and list_models(): one interface, │
│                provider picked from settings               │
│  llm/prompt.rs build the Indonesian prompt per level       │
│  llm/claude.rs Anthropic Messages API, streaming (SSE)     │
│  llm/openai.rs OpenAI Chat Completions (SSE), also every   │
│                OpenAI-compatible server                    │
│  llm/gemini.rs Gemini streamGenerateContent (SSE)          │
│  llm/ollama.rs local /api/chat, streaming (NDJSON)         │
│  commands.rs   explain, cancel, settings, key, models      │
│                                                            │
│ Web UI (src, Vite + TypeScript + Tailwind CSS)             │
│  explanation view with streaming Markdown                  │
│  editable code box, level switch, copy, stop, retry        │
│  settings panel with a hotkey recorder                     │
└────────────────────────────────────────────────────────────┘
```

All network calls happen in Rust, so the web view has a strict Content
Security Policy and never sees an API key.

### Explain flow

1. The global shortcut fires.
2. Rust waits until the user lets go of the modifier keys, sends `Ctrl+C` to
   the focused app, and waits for the clipboard sequence number to change.
3. The selected text is read and the previous clipboard text is put back.
4. The window moves next to the cursor, comes to the front, and gets a
   `captured` event with the code and the guessed language.
5. The UI calls `explain` with a channel. Rust streams text chunks from the
   chosen provider into that channel until the answer ends or the user presses
   stop.

### Prompt shape

The user message carries the guessed language, the level and the code with
line numbers. The system prompt asks for Markdown with a short summary first
and then one `###` section per line or group of lines, each with a plain
explanation and, where useful, an example with real values. Code longer than
300 lines or 20,000 characters is refused with a clear message instead of
being cut silently.

### Providers

Every provider sits behind the same two calls in `llm/mod.rs`:
`explain(target, system, user, cancel, on_chunk)` and `list_models(target)`.
A `Target` is the provider, base URL, model and key taken from settings. The
UI never needs to know which provider answered.

| Provider | API | Key (settings or env var) | Default address |
|---|---|---|---|
| Claude | Messages API, `anthropic-version: 2026-10-21` | `ANTHROPIC_API_KEY` | `https://api.anthropic.com` |
| OpenAI | Chat Completions | `OPENAI_API_KEY` | `https://api.openai.com/v1` |
| Gemini | `streamGenerateContent?alt=sse` | `GEMINI_API_KEY` or `GOOGLE_API_KEY` | `https://generativelanguage.googleapis.com/v1beta` |
| OpenAI-compatible | Chat Completions | `PLAINCODE_COMPATIBLE_API_KEY` (optional) | none, you enter it (for example `http://localhost:1234/v1`) |
| Ollama | `/api/chat` (NDJSON) | none | `http://localhost:11434` |

- Claude defaults to `claude-opus-5-5`, takes `output_config.effort`
  (`low`, `medium`, `high`) and opts into server-side refusal fallbacks
  (`fallbacks: "default"`) on models that support them.
- OpenAI, Gemini and compatible servers have no default model, because their
  model names change often. The settings panel fills a list from the
  provider's own model endpoint.
- Local servers (Ollama, anything on `localhost`) skip the system proxy.
- Refusals, cut-off answers, bad keys, missing models and servers that are
  not running each get their own plain Indonesian message.
- Keys come from Windows Credential Manager (saved from the settings panel)
  or the provider's environment variable. They are never written to the repo
  or to `settings.json`.

## Milestones

1. **Docs**: plan, README, MIT license.
2. **Scaffold**: Tauri 2 + Vite + TypeScript + Tailwind, app icon.
3. **CI**: tests and a Windows installer build on GitHub Actions.
4. **Backend core**: settings, secret storage, language guess, prompt builder.
5. **Providers**: Claude, OpenAI, Gemini, OpenAI-compatible and Ollama
   streaming behind one interface, model lists, cancel.
6. **Desktop glue**: global hotkey, selection capture, window placement, tray,
   single instance.
7. **UI**: explanation view, streaming Markdown, level switch, copy and stop.
8. **Settings UI**: provider, address, model list, key per provider, effort,
   hotkey recorder.
9. **Polish**: README usage, demo GIF, troubleshooting, release workflow.

## Testing

- Rust unit tests for everything that does not need a desktop: every
  provider against a local mock HTTP server, SSE and NDJSON parsing, prompt building, limits, language guess, settings load and save,
  window placement math, hotkey validation.
- Vitest for the UI helpers: Markdown rendering and sanitising, hotkey
  recorder, text stats.
- CI on `windows-latest` runs both test suites and builds the NSIS and MSI
  installers. A Linux job runs `cargo fmt`, `clippy` and the tests.

Things that need a real Windows desktop (the hotkey, sending `Ctrl+C` to other
apps, tray behaviour) are checked by hand. See the checklist in the README.

# PlainCode

Floating Windows tool that explains code line by line in plain Indonesian,
with the AI provider you choose: Claude, OpenAI, Gemini, any
OpenAI-compatible server (OpenRouter, Groq, LM Studio, …) or an offline
Ollama model.

![PlainCode: select code, press Ctrl+Alt+E, read the explanation](docs/demo.gif)

<sub>UI preview: an illustration drawn from the app's own layout and its
built-in sample answer, not a screen recording. The
[Demo GIF workflow](.github/workflows/demo-gif.yml) records the real web UI
on every UI change, and a recording on Windows will replace this one.</sub>

## How it works

1. Select code in any app: VS Code, a browser, a PDF, a chat.
2. Press `Ctrl+Alt+E`.
3. A small always-on-top window explains every line, with example values
   ("`total` becomes 24500"), while the answer streams in.

- **Pemula / Ringkas**: a full explanation for beginners, or one sentence per
  line. Switch in the title bar, and the explanation is redone at the new level.
- **Edit and re-run**: the captured code is editable. `Ctrl+Enter` explains it
  again, and so does the hotkey while the window is focused.
- **Stays out of the way**: `Esc` or the close button hides it to the tray.
  Your clipboard is restored after the code is captured.

## Install on Windows

PlainCode has no release page yet. Get the installer from CI:

1. Open the [CI workflow](https://github.com/cendysaputra/PlainCode/actions/workflows/ci.yml)
   and pick the latest green run on `main`.
2. Download the **PlainCode-windows-installers** artifact and unzip it.
3. Run `PlainCode_0.1.0_x64-setup.exe` (or the `.msi`). The installer is not
   signed yet, so Windows SmartScreen may warn: choose *More info → Run anyway*.

PlainCode starts in the tray. Left-click the tray icon to open it, and
right-click for *Pengaturan* and *Keluar*.

## Choose an AI provider

Open *Pengaturan* (the gear icon), pick a provider, then set the model and
the key. *Ambil daftar* fills the model list from the provider itself.

| Provider | Key | Address | Model |
|---|---|---|---|
| Claude | `ANTHROPIC_API_KEY` | built in | `claude-opus-5-5` by default |
| OpenAI | `OPENAI_API_KEY` | `https://api.openai.com/v1` | pick from the list |
| Gemini | `GEMINI_API_KEY` or `GOOGLE_API_KEY` | `https://generativelanguage.googleapis.com/v1beta` | pick from the list |
| OpenAI-compatible | `PLAINCODE_COMPATIBLE_API_KEY` (optional) | yours, up to `/v1` | pick from the list |
| Ollama (offline) | none | `http://localhost:11434` | `qwen2.5-coder:7b` by default |

### API keys

Paste the key in *Pengaturan* and press *Simpan key*. It is stored in Windows
Credential Manager under `PlainCode`, never in `settings.json` or in this
repo. *Hapus key* removes it.

Or set the environment variable from the table, for example in PowerShell:

```powershell
setx ANTHROPIC_API_KEY "sk-ant-..."
```

Then restart PlainCode. A key saved in *Pengaturan* wins over the variable.

### Offline with Ollama

```powershell
winget install Ollama.Ollama
ollama pull qwen2.5-coder:7b
```

Pick *Ollama* in *Pengaturan*. Nothing leaves your computer. A bigger coder
model explains better if your machine can run it.

### LM Studio, OpenRouter, Groq and others

Pick *Server OpenAI-compatible* and enter the address up to `/v1`:

- LM Studio: `http://localhost:1234/v1` (start its local server first)
- OpenRouter: `https://openrouter.ai/api/v1`
- Groq: `https://api.groq.com/openai/v1`

Save the server's key in *Pengaturan* if it needs one.

## Change the hotkey

In *Pengaturan*, click the hotkey box and press a new combination. It must
use `Ctrl`, `Alt` or `Win`, and copy, paste, cut, select-all, undo and save
are refused. If another app already owns the hotkey, PlainCode says so in a
banner and keeps running from the tray.

## Troubleshooting

- **"Tidak ada teks yang terpilih"**: PlainCode copies the selection with
  `Ctrl+C`. Some terminals copy with `Ctrl+Shift+C` instead, so paste the code
  in the window there.
- **Nothing happens in an app running as administrator**: Windows blocks a
  normal app from sending keys to it. Run PlainCode as administrator too, or
  paste the code.
- **Key or model errors**: the message says what is wrong and offers *Buka
  pengaturan*. Settings live in
  `%APPDATA%\com.cendysaputra.plaincode\settings.json`.

## Develop

Needs Node 20+, Rust (stable) and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for Windows.

```powershell
npm ci
npm run tauri dev      # the app with hot reload
npm run tauri build    # installers in src-tauri/target/release/bundle
```

```sh
npm run dev            # the UI alone in a browser, with a sample answer
npm run typecheck && npm test
cd src-tauri && cargo test && cargo clippy --all-targets -- -D warnings
```

`npm run dev` runs the UI without Tauri in a preview mode that streams a fixed
sample answer. Add `?demo` to the address to load the sample code.
`node scripts/demo-gif.mjs` records the demo GIF from it (needs Playwright's
Chromium and ffmpeg). See [plan.md](plan.md) for the design.

### Test by hand on Windows

These parts can only be checked on a real Windows desktop:

- [ ] The hotkey works with VS Code, Chrome, Notepad and Windows Terminal in focus.
- [ ] The clipboard holds the old text (or picture) again after a capture.
- [ ] The window opens near the cursor, on the right monitor, and stays on top.
- [ ] Tray: left-click opens, *Pengaturan* opens settings, *Keluar* quits.
- [ ] A key saved in *Pengaturan* shows in Credential Manager as `PlainCode`.
- [ ] Starting PlainCode twice brings the first window forward.
- [ ] Each provider streams an answer, and a wrong key gives a clear message.

## License

[MIT](LICENSE) © 2026 Cendy Saputra

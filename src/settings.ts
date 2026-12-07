// The settings panel: provider, address, model, API key, hotkey, window options.

import * as api from "./api";
import { $, icons, show } from "./dom";
import { escapeHtml } from "./markdown";
import { record } from "./hotkey";
import { PROVIDER_FIELDS, type KeyStatus, type ProviderId, type ProviderInfo, type Settings } from "./types";

let panel: HTMLElement | null = null;

export function settingsOpen(): boolean {
  return !!panel && !panel.classList.contains("hidden");
}

export function closeSettings(): void {
  if (panel) show(panel, false);
}

const URL_PLACEHOLDER: Record<ProviderId, string> = {
  claude: "",
  openai: "https://api.openai.com/v1",
  gemini: "https://generativelanguage.googleapis.com/v1beta",
  compatible: "http://localhost:1234/v1 (LM Studio), https://openrouter.ai/api/v1, …",
  ollama: "http://localhost:11434",
};

const PROVIDER_HELP: Record<ProviderId, string> = {
  claude: "Pakai API key dari console.anthropic.com.",
  openai: "Pakai API key dari platform.openai.com.",
  gemini: "Pakai API key dari aistudio.google.com.",
  compatible: "Server apa saja yang meniru API OpenAI: LM Studio, OpenRouter, Groq, vLLM, dan lainnya. Isi alamat sampai /v1.",
  ollama: "Jalan offline di komputermu. Pasang Ollama, lalu jalankan: ollama pull qwen2.5-coder:7b",
};

function keyLine(k: KeyStatus): string {
  switch (k.source) {
    case "stored":
      return `Tersimpan di Windows Credential Manager (${escapeHtml(k.hint)}).`;
    case "env":
      return `Dibaca dari variabel lingkungan ${escapeHtml(k.envVar)} (${escapeHtml(k.hint)}).`;
    default:
      return k.required ? "Belum ada API key." : "Tanpa API key (opsional untuk server ini).";
  }
}

/**
 * Open the panel inside `root`. `onSaved` gets the settings the backend kept
 * after a successful save.
 */
export async function openSettings(
  root: HTMLElement,
  current: Settings,
  onSaved: (s: Settings) => void,
): Promise<void> {
  panel = root;
  let draft: Settings = { ...current };
  let list: ProviderInfo[] = await api.providers();
  let recording = false;

  root.innerHTML = `
    <header data-tauri-drag-region class="flex h-10 shrink-0 items-center gap-2 border-b border-slate-200 px-2 dark:border-slate-700/70">
      <button type="button" id="s-back" class="icon-btn" title="Kembali (Esc)">${icons.back}</button>
      <span data-tauri-drag-region class="flex-1 font-semibold">Pengaturan</span>
    </header>
    <form id="s-form" class="min-h-0 flex-1 space-y-4 overflow-y-auto px-4 py-3" autocomplete="off">
      <fieldset class="space-y-2">
        <legend class="field-title">Penyedia AI</legend>
        <select id="s-provider" class="field"></select>
        <p id="s-help" class="hint"></p>
      </fieldset>

      <fieldset id="s-url-row" class="space-y-1">
        <label for="s-url" class="field-title">Alamat server</label>
        <input id="s-url" class="field font-mono" spellcheck="false" />
      </fieldset>

      <fieldset class="space-y-1">
        <label for="s-model" class="field-title">Model</label>
        <div class="flex gap-2">
          <input id="s-model" class="field font-mono" spellcheck="false" list="s-models" placeholder="Pilih atau ketik nama model" />
          <button type="button" id="s-list-models" class="btn-secondary shrink-0">Ambil daftar</button>
        </div>
        <datalist id="s-models"></datalist>
        <p id="s-models-msg" class="hint"></p>
      </fieldset>

      <fieldset id="s-effort-row" class="space-y-1">
        <label for="s-effort" class="field-title">Seberapa dalam berpikir</label>
        <select id="s-effort" class="field">
          <option value="low">Cepat</option>
          <option value="medium">Sedang</option>
          <option value="high">Teliti (lebih lambat)</option>
        </select>
      </fieldset>

      <fieldset id="s-key-row" class="space-y-1">
        <label for="s-key" class="field-title">API key</label>
        <p id="s-key-status" class="hint"></p>
        <div class="flex gap-2">
          <input id="s-key" type="password" class="field font-mono" spellcheck="false" placeholder="Tempel API key baru" />
          <button type="button" id="s-key-save" class="btn-secondary shrink-0">Simpan key</button>
        </div>
        <div class="flex items-center gap-2">
          <p id="s-key-msg" class="hint flex-1"></p>
          <button type="button" id="s-key-delete" class="text-xs text-red-600 underline underline-offset-2 dark:text-red-400">Hapus key</button>
        </div>
      </fieldset>

      <fieldset class="space-y-1">
        <span class="field-title">Hotkey</span>
        <button type="button" id="s-hotkey" class="field text-left font-mono"></button>
        <p id="s-hotkey-msg" class="hint">Klik, lalu tekan kombinasi baru. Harus pakai Ctrl, Alt atau Win.</p>
      </fieldset>

      <fieldset class="space-y-2">
        <span class="field-title">Jendela</span>
        <label class="check"><input type="checkbox" id="s-top" /> Selalu di atas jendela lain</label>
        <label class="check"><input type="checkbox" id="s-follow" /> Muncul di dekat kursor</label>
        <label class="check"><input type="checkbox" id="s-restore" /> Kembalikan isi clipboard setelah mengambil kode</label>
      </fieldset>
    </form>
    <footer class="flex shrink-0 items-center gap-2 border-t border-slate-200 px-4 py-2 dark:border-slate-700/70">
      <p id="s-error" class="min-w-0 flex-1 text-xs text-red-600 dark:text-red-400"></p>
      <button type="button" id="s-cancel" class="btn-secondary">Batal</button>
      <button type="button" id="s-save" class="btn-primary">Simpan</button>
    </footer>
  `;

  const f = {
    provider: $<HTMLSelectElement>(root, "#s-provider"),
    help: $(root, "#s-help"),
    urlRow: $(root, "#s-url-row"),
    url: $<HTMLInputElement>(root, "#s-url"),
    model: $<HTMLInputElement>(root, "#s-model"),
    models: $<HTMLDataListElement>(root, "#s-models"),
    listModels: $<HTMLButtonElement>(root, "#s-list-models"),
    modelsMsg: $(root, "#s-models-msg"),
    effortRow: $(root, "#s-effort-row"),
    effort: $<HTMLSelectElement>(root, "#s-effort"),
    keyRow: $(root, "#s-key-row"),
    keyStatus: $(root, "#s-key-status"),
    key: $<HTMLInputElement>(root, "#s-key"),
    keySave: $<HTMLButtonElement>(root, "#s-key-save"),
    keyDelete: $<HTMLButtonElement>(root, "#s-key-delete"),
    keyMsg: $(root, "#s-key-msg"),
    hotkey: $<HTMLButtonElement>(root, "#s-hotkey"),
    hotkeyMsg: $(root, "#s-hotkey-msg"),
    top: $<HTMLInputElement>(root, "#s-top"),
    follow: $<HTMLInputElement>(root, "#s-follow"),
    restore: $<HTMLInputElement>(root, "#s-restore"),
    error: $(root, "#s-error"),
    save: $<HTMLButtonElement>(root, "#s-save"),
  };

  f.provider.innerHTML = list
    .map((p) => `<option value="${p.id}">${escapeHtml(p.label === "server OpenAI-compatible" ? "Server OpenAI-compatible (LM Studio, OpenRouter, Groq…)" : p.label)}</option>`)
    .join("");

  const info = (): ProviderInfo => list.find((p) => p.id === draft.provider) ?? list[0];

  /** Copy the visible provider fields back into the draft. */
  function readProviderFields(): void {
    const [urlField, modelField] = PROVIDER_FIELDS[draft.provider];
    if (urlField) (draft[urlField] as string) = f.url.value.trim();
    (draft[modelField] as string) = f.model.value.trim();
    draft.effort = f.effort.value as Settings["effort"];
  }

  function renderProvider(): void {
    const p = info();
    const [urlField, modelField] = PROVIDER_FIELDS[p.id];
    f.provider.value = p.id;
    f.help.textContent = PROVIDER_HELP[p.id];
    show(f.urlRow, !!urlField);
    f.url.value = urlField ? (draft[urlField] as string) : "";
    f.url.placeholder = URL_PLACEHOLDER[p.id];
    f.model.value = draft[modelField] as string;
    f.models.innerHTML = "";
    f.modelsMsg.textContent = "";
    show(f.effortRow, p.id === "claude");
    f.effort.value = draft.effort;
    show(f.keyRow, p.takesKey);
    f.keyStatus.textContent = keyLine(p.key);
    if (p.key.envVar && p.key.source === "missing") {
      f.keyStatus.textContent += ` Bisa juga lewat variabel lingkungan ${p.envVars.join(" atau ")}.`;
    }
    show(f.keyDelete, p.key.source === "stored");
    f.key.value = "";
    f.keyMsg.textContent = "";
  }

  function renderRest(): void {
    f.hotkey.textContent = draft.hotkey;
    f.top.checked = draft.alwaysOnTop;
    f.follow.checked = draft.followCursor;
    f.restore.checked = draft.restoreClipboard;
  }

  f.provider.addEventListener("change", () => {
    readProviderFields();
    draft.provider = f.provider.value as ProviderId;
    renderProvider();
  });

  f.listModels.addEventListener("click", async () => {
    const p = info();
    const [urlField] = PROVIDER_FIELDS[p.id];
    f.listModels.disabled = true;
    f.modelsMsg.textContent = "Mengambil daftar model…";
    try {
      const names = await api.listModels(p.id, urlField ? f.url.value.trim() || null : null);
      f.models.innerHTML = names.map((n) => `<option value="${escapeHtml(n)}"></option>`).join("");
      f.modelsMsg.textContent = names.length
        ? `${names.length} model ditemukan. Klik kotak model untuk memilih.`
        : "Server tidak memberi daftar model. Ketik namanya langsung.";
      if (names.length && !f.model.value) f.model.value = names[0];
    } catch (err) {
      f.modelsMsg.textContent = String(err instanceof Error ? err.message : err);
    } finally {
      f.listModels.disabled = false;
    }
  });

  f.keySave.addEventListener("click", async () => {
    const p = info();
    try {
      const status = await api.saveApiKey(p.id, f.key.value);
      list = list.map((x) => (x.id === p.id ? { ...x, key: status } : x));
      renderProvider();
      f.keyMsg.textContent = "Key tersimpan.";
    } catch (err) {
      f.keyMsg.textContent = String(err instanceof Error ? err.message : err);
    }
  });

  f.keyDelete.addEventListener("click", async () => {
    const p = info();
    try {
      const status = await api.deleteApiKey(p.id);
      list = list.map((x) => (x.id === p.id ? { ...x, key: status } : x));
      renderProvider();
      f.keyMsg.textContent = "Key dihapus.";
    } catch (err) {
      f.keyMsg.textContent = String(err instanceof Error ? err.message : err);
    }
  });

  f.hotkey.addEventListener("click", () => {
    recording = true;
    f.hotkey.textContent = "Tekan kombinasi…";
    f.hotkey.classList.add("ring-2", "ring-brand-400");
    f.hotkeyMsg.textContent = "Esc untuk batal.";
  });
  f.hotkey.addEventListener("blur", () => stopRecording());

  function stopRecording(message = "Klik, lalu tekan kombinasi baru. Harus pakai Ctrl, Alt atau Win."): void {
    recording = false;
    f.hotkey.classList.remove("ring-2", "ring-brand-400");
    f.hotkey.textContent = draft.hotkey;
    f.hotkeyMsg.textContent = message;
  }

  root.addEventListener("keydown", (e) => {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return stopRecording();
    const r = record(e);
    if (r.kind === "partial") f.hotkey.textContent = r.text ? `${r.text}+…` : "Tekan kombinasi…";
    else if (r.kind === "invalid") f.hotkeyMsg.textContent = `${r.text}: ${r.reason}`;
    else {
      draft.hotkey = r.text;
      stopRecording(`Hotkey baru: ${r.text}. Klik Simpan untuk memakainya.`);
    }
  });

  const close = () => show(root, false);
  $(root, "#s-back").addEventListener("click", close);
  $(root, "#s-cancel").addEventListener("click", close);

  f.save.addEventListener("click", async () => {
    readProviderFields();
    draft.alwaysOnTop = f.top.checked;
    draft.followCursor = f.follow.checked;
    draft.restoreClipboard = f.restore.checked;
    f.error.textContent = "";
    f.save.disabled = true;
    try {
      const saved = await api.saveSettings(draft);
      draft = { ...saved };
      onSaved(saved);
      close();
    } catch (err) {
      f.error.textContent = String(err instanceof Error ? err.message : err);
    } finally {
      f.save.disabled = false;
    }
  });

  renderProvider();
  renderRest();
  show(root, true);
  f.provider.focus();
}

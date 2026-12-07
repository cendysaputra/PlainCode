// The PlainCode window: code box, streamed explanation, settings.

import "./styles.css";
import * as api from "./api";
import { $, icons, show } from "./dom";
import { escapeHtml, renderMarkdown } from "./markdown";
import { previewCapture } from "./preview";
import { openSettings, closeSettings, settingsOpen } from "./settings";
import { codeStats, linesLabel, markdownToPlain } from "./text";
import type { Captured, Level, Settings, StreamEvent } from "./types";

const app = $<HTMLDivElement>(document, "#app");

app.innerHTML = `
  <header data-tauri-drag-region class="flex h-10 shrink-0 items-center gap-2 border-b border-slate-200 px-3 dark:border-slate-700/70">
    <img src="/logo.svg" alt="" class="pointer-events-none size-5" />
    <span data-tauri-drag-region class="font-semibold tracking-tight">PlainCode</span>
    <div data-tauri-drag-region class="flex-1"></div>
    <div id="level" role="radiogroup" aria-label="Tingkat penjelasan" class="flex rounded-md bg-slate-100 p-0.5 text-xs dark:bg-slate-800">
      <button type="button" role="radio" data-level="beginner" class="level-btn">Pemula</button>
      <button type="button" role="radio" data-level="concise" class="level-btn">Ringkas</button>
    </div>
    <button type="button" id="open-settings" class="icon-btn" title="Pengaturan">${icons.settings}</button>
    <button type="button" id="hide" class="icon-btn hover:!bg-red-500 hover:!text-white" title="Sembunyikan (Esc)">${icons.close}</button>
  </header>

  <div id="banner" class="hidden shrink-0 border-b border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800/60 dark:bg-amber-950/50 dark:text-amber-200"></div>

  <section id="code-box" class="shrink-0 border-b border-slate-200 dark:border-slate-700/70">
    <button type="button" id="code-toggle" class="flex w-full items-center gap-1.5 px-3 py-1.5 text-left text-xs text-slate-500 hover:bg-slate-50 dark:text-slate-400 dark:hover:bg-slate-800/60">
      <span id="code-chevron">${icons.chevron}</span>
      <span class="font-medium text-slate-700 dark:text-slate-200">Kode</span>
      <span id="code-meta"></span>
    </button>
    <div id="code-body" class="px-3 pb-2">
      <textarea id="code" spellcheck="false" placeholder="Tempel kode di sini, atau blok kode di aplikasi mana saja lalu tekan hotkey."
        class="block h-32 w-full resize-y rounded-md border border-slate-200 bg-slate-50 p-2 font-mono text-xs leading-relaxed select-text focus:border-brand-400 focus:outline-none dark:border-slate-700 dark:bg-slate-800/70"></textarea>
      <div class="mt-1.5 flex items-center gap-2">
        <span id="code-limit" class="flex-1 text-xs text-red-600 dark:text-red-400"></span>
        <button type="button" id="explain" class="btn-primary">Jelaskan <kbd class="ml-1 opacity-70">Ctrl+Enter</kbd></button>
      </div>
    </div>
  </section>

  <main id="output" class="relative min-h-0 flex-1 overflow-y-auto px-4 py-3">
    <div id="empty" class="flex h-full flex-col items-center justify-center gap-3 text-center text-slate-500 dark:text-slate-400">
      <img src="/logo.svg" alt="" class="size-10 opacity-80" />
      <p class="max-w-64 leading-relaxed">Blok kode di aplikasi mana saja, lalu tekan <kbd id="empty-hotkey" class="kbd">Ctrl+Alt+E</kbd>.</p>
      <p class="text-xs">Atau tempel kodenya di kotak di atas.</p>
    </div>
    <div id="notices" class="mb-2 space-y-1.5"></div>
    <article id="explanation" class="explanation select-text"></article>
    <div id="error" class="hidden rounded-md border border-red-200 bg-red-50 p-3 text-red-800 dark:border-red-900/60 dark:bg-red-950/40 dark:text-red-200">
      <p id="error-text" class="leading-relaxed"></p>
      <button type="button" id="error-settings" class="mt-2 hidden text-xs font-medium underline underline-offset-2">Buka pengaturan</button>
    </div>
  </main>

  <footer class="flex h-9 shrink-0 items-center gap-2 border-t border-slate-200 px-3 text-xs text-slate-500 dark:border-slate-700/70 dark:text-slate-400">
    <span id="dot" class="size-2 shrink-0 rounded-full bg-slate-300 dark:bg-slate-600"></span>
    <span id="status" class="min-w-0 flex-1 truncate"></span>
    <button type="button" id="copy" class="footer-btn hidden">${icons.copy}<span>Salin</span></button>
    <button type="button" id="stop" class="footer-btn hidden">${icons.stop}<span>Stop</span></button>
    <button type="button" id="retry" class="footer-btn hidden">${icons.retry}<span>Ulangi</span></button>
  </footer>

  <div id="settings" class="hidden absolute inset-0 z-10 flex flex-col bg-white dark:bg-slate-900"></div>
`;

const el = {
  levelBtns: [...app.querySelectorAll<HTMLButtonElement>("[data-level]")],
  banner: $(app, "#banner"),
  codeToggle: $(app, "#code-toggle"),
  codeChevron: $(app, "#code-chevron"),
  codeMeta: $(app, "#code-meta"),
  codeBody: $(app, "#code-body"),
  code: $<HTMLTextAreaElement>(app, "#code"),
  codeLimit: $(app, "#code-limit"),
  explainBtn: $<HTMLButtonElement>(app, "#explain"),
  output: $(app, "#output"),
  empty: $(app, "#empty"),
  emptyHotkey: $(app, "#empty-hotkey"),
  notices: $(app, "#notices"),
  explanation: $(app, "#explanation"),
  error: $(app, "#error"),
  errorText: $(app, "#error-text"),
  errorSettings: $(app, "#error-settings"),
  dot: $(app, "#dot"),
  status: $(app, "#status"),
  copy: $<HTMLButtonElement>(app, "#copy"),
  stop: $<HTMLButtonElement>(app, "#stop"),
  retry: $<HTMLButtonElement>(app, "#retry"),
  settings: $(app, "#settings"),
};

// ---------------------------------------------------------------- state

let settings: Settings;
let hotkey = "Ctrl+Alt+E";
let language: string | null = null;
let markdown = "";
let running = false;
let runSeq = 0;
let model = "";
let renderQueued = false;

// ---------------------------------------------------------------- code box

function setCodeOpen(open: boolean): void {
  show(el.codeBody, open);
  el.codeChevron.firstElementChild?.classList.toggle("rotate-90", open);
}

function updateCodeMeta(): void {
  const stats = codeStats(el.code.value);
  const parts: string[] = [];
  if (language) parts.push(language);
  if (stats.lines) parts.push(linesLabel(stats.lines));
  el.codeMeta.textContent = parts.length ? `· ${parts.join(" · ")}` : "";
  el.codeLimit.textContent = stats.tooLong ?? "";
  el.explainBtn.disabled = !stats.lines || !!stats.tooLong;
}

el.codeToggle.addEventListener("click", () => setCodeOpen(el.codeBody.classList.contains("hidden")));
el.code.addEventListener("input", () => {
  language = null;
  updateCodeMeta();
});
el.code.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    void runExplain();
  }
});
el.explainBtn.addEventListener("click", () => void runExplain());

// ---------------------------------------------------------------- output

function setStatus(text: string, state: "idle" | "busy" | "ok" | "error"): void {
  el.status.textContent = text;
  el.dot.className = "size-2 shrink-0 rounded-full " + {
    idle: "bg-slate-300 dark:bg-slate-600",
    busy: "bg-brand-500 animate-pulse",
    ok: "bg-emerald-500",
    error: "bg-red-500",
  }[state];
}

function idleStatus(): string {
  return `Siap · ${hotkey}`;
}

function updateButtons(): void {
  show(el.stop, running);
  show(el.retry, !running && (markdown !== "" || !el.error.classList.contains("hidden")));
  show(el.copy, !running && markdown !== "");
}

function scheduleRender(): void {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    const atBottom = el.output.scrollHeight - el.output.scrollTop - el.output.clientHeight < 40;
    el.explanation.innerHTML = renderMarkdown(markdown, language);
    if (running) el.explanation.insertAdjacentHTML("beforeend", `<span class="caret"></span>`);
    if (atBottom && running) el.output.scrollTop = el.output.scrollHeight;
  });
}

function addNotice(text: string): void {
  const p = document.createElement("p");
  p.className = "rounded-md bg-amber-50 px-2.5 py-1.5 text-xs text-amber-900 dark:bg-amber-950/50 dark:text-amber-200";
  p.textContent = text;
  el.notices.append(p);
}

const SETTINGS_ERRORS = new Set(["missing_key", "auth", "settings", "model_not_found", "unreachable"]);

function showError(message: string, code = ""): void {
  el.errorText.textContent = message;
  show(el.errorSettings, SETTINGS_ERRORS.has(code));
  show(el.error, true);
  show(el.empty, false);
  setStatus("Gagal", "error");
}

function clearOutput(): void {
  markdown = "";
  el.explanation.innerHTML = "";
  el.notices.innerHTML = "";
  show(el.error, false);
}

function onStream(e: StreamEvent): void {
  switch (e.kind) {
    case "started":
      model = e.model;
      if (e.language && !language) {
        language = e.language;
        updateCodeMeta();
      }
      setStatus(`Menjelaskan · ${e.provider} · ${e.model}`, "busy");
      break;
    case "text":
      markdown += e.text;
      scheduleRender();
      break;
    case "notice":
      addNotice(e.message);
      break;
    case "done":
      running = false;
      if (e.truncated) {
        addNotice("Penjelasannya terpotong karena terlalu panjang. Coba mode Ringkas, atau blok kode yang lebih sedikit.");
      }
      setStatus(`Selesai · ${model}`, "ok");
      scheduleRender();
      break;
    case "error":
      running = false;
      scheduleRender();
      showError(e.message, e.code);
      break;
    case "cancelled":
      running = false;
      setStatus("Dihentikan", "idle");
      scheduleRender();
      break;
  }
  updateButtons();
}

async function runExplain(level: Level = settings.level): Promise<void> {
  const code = el.code.value;
  const stats = codeStats(code);
  if (!stats.lines || stats.tooLong) {
    setCodeOpen(true);
    el.code.focus();
    return;
  }
  if (running) await api.cancelExplain();
  const seq = ++runSeq;
  clearOutput();
  show(el.empty, false);
  running = true;
  model = "";
  setStatus("Menyiapkan…", "busy");
  updateButtons();
  el.output.scrollTop = 0;
  try {
    await api.explain(code, level, (e) => {
      if (seq === runSeq) onStream(e);
    });
  } catch (err) {
    if (seq === runSeq) {
      running = false;
      showError(err instanceof Error ? err.message : String(err));
      updateButtons();
    }
  }
}

el.stop.addEventListener("click", () => void api.cancelExplain());
el.retry.addEventListener("click", () => void runExplain());
el.copy.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(markdownToPlain(markdown));
    const label = el.copy.querySelector("span");
    if (label) {
      label.textContent = "Tersalin";
      setTimeout(() => (label.textContent = "Salin"), 1500);
    }
  } catch {
    setStatus("Gagal menyalin ke clipboard", "error");
  }
});
el.errorSettings.addEventListener("click", () => void showSettings());

// Links in an explanation open in the system browser, never in this window.
el.explanation.addEventListener("click", (e) => {
  const a = (e.target as HTMLElement).closest<HTMLAnchorElement>("a[data-external]");
  if (!a) return;
  e.preventDefault();
  void api.openExternal(a.href);
});

// ---------------------------------------------------------------- level

function renderLevel(): void {
  for (const b of el.levelBtns) {
    const on = b.dataset.level === settings.level;
    b.setAttribute("aria-checked", String(on));
    b.classList.toggle("level-on", on);
  }
}

for (const b of el.levelBtns) {
  b.addEventListener("click", async () => {
    const level = b.dataset.level as Level;
    if (level === settings.level) return;
    settings = await api.saveSettings({ ...settings, level });
    renderLevel();
    if (markdown || running) void runExplain(level);
  });
}

// ---------------------------------------------------------------- capture

function onCaptured(c: Captured): void {
  if (settingsOpen()) closeSettings();
  el.code.value = c.code;
  language = c.language;
  updateCodeMeta();
  setCodeOpen(false);
  void runExplain();
}

function onNothingSelected(): void {
  if (running) return;
  clearOutput();
  show(el.empty, false);
  showError(`Tidak ada teks yang terpilih. Blok kodenya dulu, lalu tekan ${hotkey}. Bisa juga tempel kodenya di kotak di atas.`);
  setStatus(idleStatus(), "idle");
  setCodeOpen(true);
  updateButtons();
}

// ---------------------------------------------------------------- settings

async function showSettings(): Promise<void> {
  await openSettings(el.settings, settings, (saved) => {
    settings = saved;
    hotkey = saved.hotkey;
    el.emptyHotkey.textContent = hotkey;
    renderLevel();
    show(el.banner, false);
    if (!running) setStatus(idleStatus(), "idle");
  });
}

$(app, "#open-settings").addEventListener("click", () => void showSettings());
$(app, "#hide").addEventListener("click", () => void api.hideWindow());

document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.defaultPrevented) return;
  if (settingsOpen()) closeSettings();
  else void api.hideWindow();
});

// ---------------------------------------------------------------- start

async function start(): Promise<void> {
  settings = await api.getSettings();
  const status = await api.appStatus();
  hotkey = status.hotkey || settings.hotkey;
  el.emptyHotkey.textContent = hotkey;
  if (status.hotkeyError) {
    el.banner.textContent = `Hotkey ${settings.hotkey} tidak bisa dipakai: ${status.hotkeyError} Ganti di Pengaturan.`;
    show(el.banner, true);
  }
  renderLevel();
  setCodeOpen(true);
  updateCodeMeta();
  setStatus(idleStatus(), "idle");
  updateButtons();

  await api.onBackendEvents({
    captured: onCaptured,
    nothingSelected: onNothingSelected,
    captureFailed: (message) => {
      if (!running) showError(message);
    },
    explainAgain: () => void runExplain(),
    openSettings: () => void showSettings(),
  });

  const last = await api.takeLastCapture();
  if (last) onCaptured(last);

  if (!api.isTauri) {
    // Browser preview: `?demo` loads the sample code as if it was captured.
    const params = new URLSearchParams(location.search);
    Object.assign(window, { plaincodeCapture: () => onCaptured(previewCapture()) });
    if (params.has("demo")) onCaptured(previewCapture());
  }
}

start().catch((err) => {
  app.innerHTML = `<p class="p-4 text-red-600">PlainCode gagal dimuat: ${escapeHtml(String(err))}</p>`;
});

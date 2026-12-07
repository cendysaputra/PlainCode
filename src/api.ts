// Calls into the Rust side, or the preview stand-in in a plain browser.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import * as preview from "./preview";
import type { AppStatus, Captured, KeyStatus, Level, ProviderId, ProviderInfo, Settings, StreamEvent } from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

let previewRun: { cancelled: boolean } | null = null;
let previewSettings = { ...preview.previewSettings };

export async function explain(code: string, level: Level, onEvent: (e: StreamEvent) => void): Promise<void> {
  if (!isTauri) {
    if (previewRun) previewRun.cancelled = true;
    const run = { cancelled: false };
    previewRun = run;
    const speed = Number(new URLSearchParams(location.search).get("speed") ?? "18");
    return preview.previewExplain(onEvent, run, speed);
  }
  const channel = new Channel<StreamEvent>();
  channel.onmessage = onEvent;
  await invoke("explain", { code, level, onEvent: channel });
}

export async function cancelExplain(): Promise<void> {
  if (!isTauri) {
    if (previewRun) previewRun.cancelled = true;
    return;
  }
  await invoke("cancel_explain");
}

export async function getSettings(): Promise<Settings> {
  return isTauri ? invoke<Settings>("get_settings") : { ...previewSettings };
}

export async function saveSettings(settings: Settings): Promise<Settings> {
  if (!isTauri) {
    previewSettings = { ...settings };
    return previewSettings;
  }
  return invoke<Settings>("save_settings", { settings });
}

export async function providers(): Promise<ProviderInfo[]> {
  return isTauri ? invoke<ProviderInfo[]>("providers") : preview.previewProviders();
}

export async function saveApiKey(provider: ProviderId, key: string): Promise<KeyStatus> {
  if (!isTauri) throw new Error("Mode pratinjau tidak menyimpan key.");
  return invoke<KeyStatus>("save_api_key", { provider, key });
}

export async function deleteApiKey(provider: ProviderId): Promise<KeyStatus> {
  if (!isTauri) throw new Error("Mode pratinjau tidak menyimpan key.");
  return invoke<KeyStatus>("delete_api_key", { provider });
}

export async function listModels(provider: ProviderId, baseUrl: string | null): Promise<string[]> {
  if (!isTauri) return provider === "claude" ? ["claude-opus-5-5"] : [];
  return invoke<string[]>("list_models", { provider, baseUrl });
}

export async function takeLastCapture(): Promise<Captured | null> {
  return isTauri ? invoke<Captured | null>("take_last_capture") : null;
}

export async function appStatus(): Promise<AppStatus> {
  return isTauri ? invoke<AppStatus>("app_status") : preview.previewStatus;
}

export async function hideWindow(): Promise<void> {
  if (isTauri) await invoke("hide_window");
}

export async function openExternal(url: string): Promise<void> {
  if (!/^https?:\/\//i.test(url)) return;
  if (isTauri) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } else {
    window.open(url, "_blank", "noopener");
  }
}

export interface Handlers {
  captured: (c: Captured) => void;
  nothingSelected: () => void;
  captureFailed: (message: string) => void;
  explainAgain: () => void;
  openSettings: () => void;
}

export async function onBackendEvents(h: Handlers): Promise<UnlistenFn[]> {
  if (!isTauri) return [];
  return Promise.all([
    listen<Captured>("plaincode://captured", (e) => h.captured(e.payload)),
    listen("plaincode://nothing-selected", () => h.nothingSelected()),
    listen<string>("plaincode://capture-failed", (e) => h.captureFailed(e.payload)),
    listen("plaincode://explain-again", () => h.explainAgain()),
    listen("plaincode://open-settings", () => h.openSettings()),
  ]);
}

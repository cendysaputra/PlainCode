// Shapes shared with the Rust side (serde camelCase).

export type ProviderId = "claude" | "openai" | "gemini" | "compatible" | "ollama";
export type Level = "beginner" | "concise";
export type Effort = "low" | "medium" | "high";

export interface Settings {
  provider: ProviderId;
  claudeModel: string;
  effort: Effort;
  openaiUrl: string;
  openaiModel: string;
  geminiUrl: string;
  geminiModel: string;
  compatibleUrl: string;
  compatibleModel: string;
  ollamaUrl: string;
  ollamaModel: string;
  level: Level;
  hotkey: string;
  alwaysOnTop: boolean;
  restoreClipboard: boolean;
  followCursor: boolean;
}

export interface KeyStatus {
  provider: ProviderId;
  source: "stored" | "env" | "missing";
  hint: string;
  envVar: string;
  canStore: boolean;
  required: boolean;
}

export interface ProviderInfo {
  id: ProviderId;
  label: string;
  needsKey: boolean;
  takesKey: boolean;
  envVars: string[];
  key: KeyStatus;
}

export interface Captured {
  code: string;
  language: string | null;
  lines: number;
}

export interface AppStatus {
  version: string;
  hotkey: string;
  hotkeyError: string | null;
}

export type StreamEvent =
  | { kind: "started"; provider: string; model: string; language: string | null }
  | { kind: "text"; text: string }
  | { kind: "notice"; message: string }
  | { kind: "done"; truncated: boolean }
  | { kind: "error"; code: string; message: string }
  | { kind: "cancelled" };

/** Per-provider fields in Settings: [address field, model field]. */
export const PROVIDER_FIELDS: Record<ProviderId, [keyof Settings | null, keyof Settings]> = {
  claude: [null, "claudeModel"],
  openai: ["openaiUrl", "openaiModel"],
  gemini: ["geminiUrl", "geminiModel"],
  compatible: ["compatibleUrl", "compatibleModel"],
  ollama: ["ollamaUrl", "ollamaModel"],
};

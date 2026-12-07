// Stand-in backend for running the UI in a plain browser (`npm run dev`
// without Tauri). Used for UI work and for the README demo GIF. It never
// calls a real model: the explanation below is a fixed sample.

import type { AppStatus, Captured, ProviderInfo, Settings, StreamEvent } from "./types";

export const SAMPLE_CODE = `const harga = [12000, 8500, 4000];
const total = harga.reduce((jumlah, h) => jumlah + h, 0);
const diskon = total > 20000 ? total * 0.1 : 0;
console.log(\`Bayar: \${total - diskon}\`);`;

const SAMPLE_ANSWER = `**Ringkasan:** Kode ini menjumlahkan harga belanjaan, memberi diskon 10% kalau totalnya lebih dari 20.000, lalu mencetak jumlah yang harus dibayar.

### Baris 1
\`\`\`js
const harga = [12000, 8500, 4000];
\`\`\`
Membuat daftar (array) bernama \`harga\` berisi tiga angka. \`const\` artinya isinya tidak akan diganti dengan daftar lain.
> Contoh: \`harga[0]\` adalah \`12000\`, \`harga[2]\` adalah \`4000\`.

### Baris 2
\`\`\`js
const total = harga.reduce((jumlah, h) => jumlah + h, 0);
\`\`\`
\`reduce\` berjalan dari harga pertama sampai terakhir dan menambahkannya satu per satu ke \`jumlah\`, yang mulai dari \`0\`.
> Contoh: 0 + 12000 = 12000, lalu + 8500 = 20500, lalu + 4000 = **24500**.

### Baris 3
\`\`\`js
const diskon = total > 20000 ? total * 0.1 : 0;
\`\`\`
Tanda \`? :\` itu "kalau ... maka ... kalau tidak ...". Kalau \`total\` lebih dari 20.000, diskonnya 10% dari total. Kalau tidak, diskonnya 0.
> Contoh: \`total = 24500\` lebih dari 20000, jadi \`diskon = 2450\`.

### Baris 4
\`\`\`js
console.log(\`Bayar: \${total - diskon}\`);
\`\`\`
Mencetak teks ke konsol. Bagian \`\${...}\` diganti dengan hasil hitungannya.
> Contoh: yang tercetak adalah \`Bayar: 22050\`.
`;

export const previewSettings: Settings = {
  provider: "claude",
  claudeModel: "claude-opus-5-5",
  effort: "medium",
  openaiUrl: "https://api.openai.com/v1",
  openaiModel: "",
  geminiUrl: "https://generativelanguage.googleapis.com/v1beta",
  geminiModel: "",
  compatibleUrl: "",
  compatibleModel: "",
  ollamaUrl: "http://localhost:11434",
  ollamaModel: "qwen2.5-coder:7b",
  level: "beginner",
  hotkey: "Ctrl+Alt+E",
  alwaysOnTop: true,
  restoreClipboard: true,
  followCursor: true,
};

export function previewProviders(): ProviderInfo[] {
  const rows: [ProviderInfo["id"], string, boolean, boolean, string[]][] = [
    ["claude", "Claude", true, true, ["ANTHROPIC_API_KEY"]],
    ["openai", "OpenAI", true, true, ["OPENAI_API_KEY"]],
    ["gemini", "Gemini", true, true, ["GEMINI_API_KEY", "GOOGLE_API_KEY"]],
    ["compatible", "server OpenAI-compatible", false, true, ["PLAINCODE_COMPATIBLE_API_KEY"]],
    ["ollama", "Ollama", false, false, []],
  ];
  return rows.map(([id, label, needsKey, takesKey, envVars]) => ({
    id,
    label,
    needsKey,
    takesKey,
    envVars,
    key: {
      provider: id,
      source: id === "claude" ? "stored" : "missing",
      hint: id === "claude" ? "sk-ant-…a1b2" : "",
      envVar: envVars[0] ?? "",
      canStore: takesKey,
      required: needsKey,
    },
  }));
}

export const previewStatus: AppStatus = { version: "preview", hotkey: "Ctrl+Alt+E", hotkeyError: null };

export function previewCapture(): Captured {
  return { code: SAMPLE_CODE, language: "JavaScript", lines: 4 };
}

/** Stream the sample answer in small pieces, like a model would. */
export async function previewExplain(
  onEvent: (e: StreamEvent) => void,
  signal: { cancelled: boolean },
  delayMs = 18,
): Promise<void> {
  onEvent({ kind: "started", provider: "Claude", model: "claude-opus-5-5", language: "JavaScript" });
  const pieces = SAMPLE_ANSWER.match(/[\s\S]{1,14}/g) ?? [];
  for (const text of pieces) {
    if (signal.cancelled) {
      onEvent({ kind: "cancelled" });
      return;
    }
    await new Promise((r) => setTimeout(r, delayMs));
    onEvent({ kind: "text", text });
  }
  onEvent({ kind: "done", truncated: false });
}

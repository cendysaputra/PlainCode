// Small text helpers shared by the UI. Limits match src-tauri/src/llm/prompt.rs.

export const MAX_LINES = 300;
export const MAX_CHARS = 20_000;

export interface CodeStats {
  lines: number;
  chars: number;
  tooLong: string | null;
}

export function codeStats(code: string): CodeStats {
  const trimmed = code.replace(/\s+$/, "");
  const lines = trimmed ? trimmed.split(/\r?\n/).length : 0;
  const chars = [...trimmed].length;
  let tooLong: string | null = null;
  if (lines > MAX_LINES) {
    tooLong = `Kodenya ${lines} baris. Maksimal ${MAX_LINES} baris.`;
  } else if (chars > MAX_CHARS) {
    tooLong = `Kodenya ${chars.toLocaleString("id-ID")} karakter. Maksimal ${MAX_CHARS.toLocaleString("id-ID")}.`;
  }
  return { lines, chars, tooLong };
}

/** "1 baris", "12 baris". */
export function linesLabel(lines: number): string {
  return `${lines} baris`;
}

/** Markdown to plain text for "copy as text": drop fences and emphasis marks. */
export function markdownToPlain(markdown: string): string {
  return markdown
    .replace(/^```[^\n]*\n?/gm, "")
    .replace(/^#{1,6}\s+/gm, "")
    .replace(/\*\*(.+?)\*\*/g, "$1")
    .replace(/(^|[^*])\*(?!\s)(.+?)\*/g, "$1$2")
    .replace(/^>\s?/gm, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

// Turn a key press into a shortcut string the Rust side understands,
// for example "Ctrl+Alt+E". Used by the shortcut recorder in settings.

export interface KeyLike {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta", "AltGraph", "OS"]);

/** The main key's name from `KeyboardEvent.code`, or null if unsupported. */
export function keyName(code: string): string | null {
  let m = /^Key([A-Z])$/.exec(code);
  if (m) return m[1];
  m = /^Digit([0-9])$/.exec(code);
  if (m) return m[1];
  m = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code);
  if (m) return code;
  const named: Record<string, string> = {
    Space: "Space", Enter: "Enter", Tab: "Tab", Backquote: "`", Minus: "-",
    Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\",
    Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
    Insert: "Insert", Delete: "Delete", Home: "Home", End: "End",
    PageUp: "PageUp", PageDown: "PageDown", ArrowUp: "Up", ArrowDown: "Down",
    ArrowLeft: "Left", ArrowRight: "Right", Pause: "Pause",
  };
  return named[code] ?? null;
}

export type Recorded =
  | { kind: "partial"; text: string }
  | { kind: "done"; text: string }
  | { kind: "invalid"; text: string; reason: string };

export function record(e: KeyLike): Recorded {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (MODIFIER_KEYS.has(e.key)) {
    return { kind: "partial", text: mods.join("+") };
  }
  const key = keyName(e.code);
  if (!key) {
    return { kind: "invalid", text: mods.join("+"), reason: "Tombol ini tidak bisa dipakai." };
  }
  const text = [...mods, key].join("+");
  if (!e.ctrlKey && !e.altKey && !e.metaKey) {
    return { kind: "invalid", text, reason: "Pakai Ctrl, Alt atau Win juga." };
  }
  return { kind: "done", text };
}

import { describe, expect, it } from "vitest";
import { keyName, record, type KeyLike } from "./hotkey";

const press = (code: string, key: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  code, key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods,
});

describe("keyName", () => {
  it("maps codes to names the Rust parser accepts", () => {
    expect(keyName("KeyE")).toBe("E");
    expect(keyName("Digit7")).toBe("7");
    expect(keyName("F12")).toBe("F12");
    expect(keyName("Space")).toBe("Space");
    expect(keyName("ArrowUp")).toBe("Up");
    expect(keyName("NumpadEnter")).toBeNull();
  });
});

describe("record", () => {
  it("builds a shortcut from modifiers and a key", () => {
    expect(record(press("KeyE", "e", { ctrlKey: true, altKey: true }))).toEqual({ kind: "done", text: "Ctrl+Alt+E" });
    expect(record(press("KeyQ", "q", { metaKey: true, shiftKey: true }))).toEqual({ kind: "done", text: "Shift+Super+Q" });
  });

  it("waits while only modifiers are held", () => {
    expect(record(press("ControlLeft", "Control", { ctrlKey: true }))).toEqual({ kind: "partial", text: "Ctrl" });
  });

  it("rejects shortcuts without Ctrl, Alt or Win", () => {
    expect(record(press("KeyE", "E", { shiftKey: true })).kind).toBe("invalid");
    expect(record(press("NumpadEnter", "Enter", { ctrlKey: true })).kind).toBe("invalid");
  });
});

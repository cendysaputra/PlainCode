import { describe, expect, it } from "vitest";
import { codeStats, linesLabel, markdownToPlain, MAX_LINES } from "./text";

describe("codeStats", () => {
  it("counts lines without trailing blank lines", () => {
    expect(codeStats("a\nb\n\n\n")).toEqual({ lines: 2, chars: 3, tooLong: null });
    expect(codeStats("   ").lines).toBe(0);
    expect(codeStats("a\r\nb").lines).toBe(2);
  });

  it("flags code over the limit", () => {
    const long = Array.from({ length: MAX_LINES + 1 }, (_, i) => `x${i}`).join("\n");
    expect(codeStats(long).tooLong).toContain(`${MAX_LINES + 1} baris`);
    expect(codeStats("x".repeat(20_001)).tooLong).toContain("karakter");
  });
});

describe("text helpers", () => {
  it("labels lines", () => {
    expect(linesLabel(4)).toBe("4 baris");
  });

  it("turns Markdown into plain text", () => {
    const md = "### Baris 1\n```js\nconst a = 1;\n```\n**Penting:** ini *contoh*.\n> Contoh: `a` = 1\n\n\n\nselesai";
    expect(markdownToPlain(md)).toBe("Baris 1\nconst a = 1;\nPenting: ini contoh.\nContoh: `a` = 1\n\nselesai");
  });
});

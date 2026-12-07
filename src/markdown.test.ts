// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { highlight, languageId, renderMarkdown } from "./markdown";

describe("languageId", () => {
  it("knows common names and aliases", () => {
    expect(languageId("JavaScript")).toBe("javascript");
    expect(languageId("C#")).toBe("csharp");
    expect(languageId("py")).toBe("python");
    expect(languageId("Brainfuck")).toBeNull();
    expect(languageId(null)).toBeNull();
  });
});

describe("renderMarkdown", () => {
  it("highlights fenced code, using the code's language for bare fences", () => {
    const html = renderMarkdown("```\nconst a = 1;\n```", "JavaScript");
    expect(html).toContain('class="hljs language-javascript"');
    expect(html).toContain('<span class="hljs-keyword">const</span>');
  });

  it("keeps an unfinished fence while streaming", () => {
    const html = renderMarkdown("Baris 1\n```js\nlet x", "JavaScript");
    expect(html).toContain("<pre><code");
    expect(html).toContain("x");
  });

  it("removes scripts, handlers and unsafe links", () => {
    const html = renderMarkdown(
      'Teks\n\n<script>alert(1)</script>\n\n<img src=x onerror="alert(1)">\n\n[a](javascript:alert(1)) [b](https://example.com)',
      null,
    );
    expect(html).not.toContain("<script");
    expect(html).not.toContain("onerror");
    expect(html).not.toContain("javascript:");
    expect(html).toContain('href="https://example.com"');
    expect(html).toContain("data-external");
  });

  it("escapes code that is not highlighted", () => {
    expect(highlight("<b>", "nope")).toBe("&lt;b&gt;");
  });
});

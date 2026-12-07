// Markdown from the model -> safe HTML with highlighted code.

import DOMPurify from "dompurify";
import { Marked, type Tokens } from "marked";
import hljs from "highlight.js/lib/core";
import bash from "highlight.js/lib/languages/bash";
import c from "highlight.js/lib/languages/c";
import cpp from "highlight.js/lib/languages/cpp";
import csharp from "highlight.js/lib/languages/csharp";
import css from "highlight.js/lib/languages/css";
import dart from "highlight.js/lib/languages/dart";
import go from "highlight.js/lib/languages/go";
import java from "highlight.js/lib/languages/java";
import javascript from "highlight.js/lib/languages/javascript";
import json from "highlight.js/lib/languages/json";
import kotlin from "highlight.js/lib/languages/kotlin";
import php from "highlight.js/lib/languages/php";
import python from "highlight.js/lib/languages/python";
import ruby from "highlight.js/lib/languages/ruby";
import rust from "highlight.js/lib/languages/rust";
import sql from "highlight.js/lib/languages/sql";
import typescript from "highlight.js/lib/languages/typescript";
import xml from "highlight.js/lib/languages/xml";

const LANGUAGES = {
  bash, c, cpp, csharp, css, dart, go, java, javascript, json, kotlin, php,
  python, ruby, rust, sql, typescript, xml,
};
for (const [name, lang] of Object.entries(LANGUAGES)) {
  hljs.registerLanguage(name, lang);
}

/** Map the names the model or `lang.rs` use to highlight.js names. */
const ALIASES: Record<string, string> = {
  "c#": "csharp", cs: "csharp", "c++": "cpp", js: "javascript", jsx: "javascript",
  ts: "typescript", tsx: "typescript", py: "python", rs: "rust", sh: "bash",
  shell: "bash", html: "xml", blade: "xml", vue: "xml", kt: "kotlin", rb: "ruby",
};

export function languageId(name: string | null | undefined): string | null {
  if (!name) return null;
  const key = name.trim().toLowerCase();
  const id = ALIASES[key] ?? key;
  return hljs.getLanguage(id) ? id : null;
}

export function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

export function highlight(code: string, language?: string | null): string {
  const id = languageId(language);
  try {
    if (id) return hljs.highlight(code, { language: id, ignoreIllegals: true }).value;
  } catch {
    // fall through to plain text
  }
  return escapeHtml(code);
}

/** The language the user's code is in, used for fences the model leaves bare. */
let defaultLanguage: string | null = null;

const marked = new Marked({
  gfm: true,
  breaks: false,
  renderer: {
    code({ text, lang }: Tokens.Code) {
      const name = (lang ?? "").split(/\s+/)[0] || defaultLanguage;
      const id = languageId(name);
      const cls = id ? `hljs language-${id}` : "hljs";
      return `<pre><code class="${cls}">${highlight(text, id)}</code></pre>\n`;
    },
    link({ href, text }: Tokens.Link) {
      // Links open in the system browser (see main.ts); only http(s).
      if (!/^https?:\/\//i.test(href)) return escapeHtml(text);
      return `<a href="${escapeHtml(href)}" rel="noreferrer noopener" data-external>${escapeHtml(text)}</a>`;
    },
  },
});

/**
 * Render Markdown to sanitised HTML. Works on partial text while it streams:
 * an unfinished code fence renders as an open code block.
 */
export function renderMarkdown(markdown: string, language?: string | null): string {
  defaultLanguage = language ?? null;
  const html = marked.parse(markdown, { async: false }) as string;
  return DOMPurify.sanitize(html, {
    ALLOWED_ATTR: ["class", "href", "rel", "data-external"],
    FORBID_TAGS: ["style", "img", "iframe", "form", "input"],
  });
}

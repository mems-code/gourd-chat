/// <reference lib="webworker" />
// 代码高亮放在 Worker 里，不阻塞界面。用 JavaScript 正则引擎，不需要 WASM（设计文档 11）。
import { bundledLanguages, createHighlighter, type BundledLanguage, type Highlighter } from "shiki";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";

export interface HighlightRequest {
  id: number;
  code: string;
  lang: string;
}

export interface HighlightResponse {
  id: number;
  /** 不认识的语言返回 null，调用方显示纯文本 */
  html: string | null;
}

let highlighter: Promise<Highlighter> | null = null;

function getHighlighter() {
  highlighter ??= createHighlighter({
    themes: ["github-light", "github-dark"],
    langs: [],
    engine: createJavaScriptRegexEngine({ forgiving: true }),
  });
  return highlighter;
}

async function highlight(code: string, lang: string): Promise<string | null> {
  if (!Object.prototype.hasOwnProperty.call(bundledLanguages, lang)) return null;
  const hl = await getHighlighter();
  if (!hl.getLoadedLanguages().includes(lang)) await hl.loadLanguage(lang as BundledLanguage);
  return hl.codeToHtml(code, {
    lang,
    themes: { light: "github-light", dark: "github-dark" },
  });
}

self.onmessage = async (e: MessageEvent<HighlightRequest>) => {
  const { id, code, lang } = e.data;
  let html: string | null = null;
  try {
    html = await highlight(code, lang);
  } catch {
    html = null;
  }
  self.postMessage({ id, html } satisfies HighlightResponse);
};

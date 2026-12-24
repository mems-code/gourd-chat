import { useEffect, useState } from "react";
import type { HighlightRequest, HighlightResponse } from "@/workers/shiki.worker";

let worker: Worker | null = null;
let nextId = 1;
const pending = new Map<number, (html: string | null) => void>();
/** 最近的高亮结果，切换消息、重新渲染时不重复计算 */
const cache = new Map<string, string | null>();
const CACHE_LIMIT = 300;

function getWorker() {
  if (!worker) {
    worker = new Worker(new URL("../workers/shiki.worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = (e: MessageEvent<HighlightResponse>) => {
      pending.get(e.data.id)?.(e.data.html);
      pending.delete(e.data.id);
    };
  }
  return worker;
}

function highlight(code: string, lang: string): Promise<string | null> {
  const key = `${lang}\0${code}`;
  if (cache.has(key)) return Promise.resolve(cache.get(key)!);
  return new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, (html) => {
      cache.set(key, html);
      if (cache.size > CACHE_LIMIT) cache.delete(cache.keys().next().value!);
      resolve(html);
    });
    getWorker().postMessage({ id, code, lang } satisfies HighlightRequest);
  });
}

/** 返回高亮后的 HTML。代码还在变化（流式生成）时合并请求，期间先保留上一次的结果。 */
export function useHighlight(code: string, lang: string): string | null {
  const [html, setHtml] = useState<string | null>(() => cache.get(`${lang}\0${code}`) ?? null);
  useEffect(() => {
    if (!lang) {
      setHtml(null);
      return;
    }
    let alive = true;
    const timer = setTimeout(() => {
      void highlight(code, lang).then((h) => {
        if (alive) setHtml(h);
      });
    }, cache.has(`${lang}\0${code}`) ? 0 : 120);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [code, lang]);
  return html;
}

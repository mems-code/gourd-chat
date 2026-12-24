import { memo, useState } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { Check, Copy } from "lucide-react";
import { useHighlight } from "@/lib/highlight";
import { ipc } from "@/lib/ipc";

/** hast 节点里用到的部分（不直接依赖 @types/hast） */
interface HastNode {
  type: string;
  tagName?: string;
  value?: string;
  properties?: { className?: unknown };
  children?: HastNode[];
}

function textOf(node: HastNode): string {
  if (node.type === "text") return node.value ?? "";
  return (node.children ?? []).map(textOf).join("");
}

export function CopyButton({ text, label = "复制" }: { text: string; label?: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={() => {
        void navigator.clipboard.writeText(text).then(() => {
          setCopied(true);
          setTimeout(() => setCopied(false), 1500);
        });
      }}
      className="rounded-md p-1 text-muted-foreground hover:bg-muted hover:text-foreground"
    >
      {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
    </button>
  );
}

function CodeBlock({ code, lang }: { code: string; lang: string }) {
  const html = useHighlight(code, lang);
  return (
    <div className="code-block my-3 overflow-hidden rounded-lg border border-border bg-muted/40">
      <div className="flex items-center justify-between border-b border-border px-3 py-1 text-xs text-muted-foreground">
        <span>{lang || "text"}</span>
        <CopyButton text={code} label="复制代码" />
      </div>
      {html ? (
        // Shiki 输出的 HTML 已转义代码内容
        <div className="overflow-x-auto px-3 py-2 text-[13px] leading-relaxed" dangerouslySetInnerHTML={{ __html: html }} />
      ) : (
        <pre className="overflow-x-auto px-3 py-2 text-[13px] leading-relaxed">
          <code>{code}</code>
        </pre>
      )}
    </div>
  );
}

const components: Components = {
  pre({ node }) {
    const code = (node as HastNode | undefined)?.children?.find((c) => c.type === "element" && c.tagName === "code");
    if (!code) return null;
    const classes = Array.isArray(code.properties?.className) ? (code.properties.className as string[]) : [];
    const lang = classes.find((c) => c.startsWith("language-"))?.slice("language-".length).toLowerCase() ?? "";
    return <CodeBlock code={textOf(code).replace(/\n$/, "")} lang={lang} />;
  },
  a({ href, children }) {
    return (
      <a
        href={href}
        title={href}
        onClick={(e) => {
          // 不在 WebView 里跳转，交给系统浏览器（设计文档 11）
          e.preventDefault();
          if (href) void ipc.openExternal(href).catch(() => {});
        }}
      >
        {children}
      </a>
    );
  },
  // CSP 不允许加载外部图片，显示成链接
  img({ src, alt }) {
    const url = typeof src === "string" ? src : "";
    return (
      <a
        href={url}
        title={url}
        onClick={(e) => {
          e.preventDefault();
          if (url) void ipc.openExternal(url).catch(() => {});
        }}
      >
        [图片{alt ? `：${alt}` : ""}]
      </a>
    );
  },
};

/** 消息正文。不渲染原始 HTML（不启用 rehype-raw）。 */
export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="markdown">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  );
});

import { memo, useState } from "react";
import { Brain, ChevronRight, CircleStop, Loader2, RotateCcw, TriangleAlert, Wallet } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ipc } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { useChat, type Msg } from "@/stores/chat";
import { useModels } from "@/stores/models";
import { CopyButton, Markdown } from "./Markdown";

function Reasoning({ text, thinking }: { text: string; thinking: boolean }) {
  // 用户没手动展开或收起时：思考中展开，正文开始后自动收起
  const [toggled, setToggled] = useState<boolean | null>(null);
  const open = toggled ?? thinking;
  return (
    <div className="mb-2 rounded-lg border border-border bg-muted/40 text-sm">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setToggled(!open)}
        className="flex w-full items-center gap-1.5 px-3 py-1.5 text-muted-foreground hover:text-foreground"
      >
        <Brain className="size-4" />
        {thinking ? "思考中…" : "已深度思考"}
        <ChevronRight className={cn("ml-auto size-4 transition-transform", open && "rotate-90")} />
      </button>
      {open && <div className="whitespace-pre-wrap border-t border-border px-3 py-2 text-muted-foreground">{text}</div>}
    </div>
  );
}

function ErrorBox({ msg, canRetry }: { msg: Msg; canRetry: boolean }) {
  const regenerate = useChat((s) => s.regenerate);
  const selected = useModels((s) => s.selected);
  const error = msg.error!;
  // 分组未开放要管理员处理，重试没有意义；余额不足充值后可以重试
  const retryable = canRetry && error.kind !== "group_unavailable";
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2 rounded-lg border border-destructive/40 bg-destructive/5 px-3 py-2 text-sm text-destructive">
      <TriangleAlert className="size-4 shrink-0" />
      <span className="min-w-0 flex-1 break-words">
        {error.message}
      </span>
      {error.kind === "quota_insufficient" && (
        <Button size="sm" variant="outline" onClick={() => void ipc.openWeb("/wallet").catch(() => {})}>
          <Wallet />
          去充值
        </Button>
      )}
      {retryable && selected && (
        <Button size="sm" variant="outline" onClick={() => void regenerate(msg.id, selected)}>
          <RotateCcw />
          重试
        </Button>
      )}
    </div>
  );
}

export const MessageItem = memo(function MessageItem({ msg, isLast }: { msg: Msg; isLast: boolean }) {
  const regenerate = useChat((s) => s.regenerate);
  const busy = useChat((s) => s.active !== null);
  const selected = useModels((s) => s.selected);

  if (msg.role === "user") {
    return (
      <div className="group flex flex-col items-end">
        <div className="max-w-[80%] whitespace-pre-wrap break-words rounded-2xl bg-primary/10 px-4 py-2">{msg.content}</div>
        <div className="mt-1 opacity-0 transition-opacity group-hover:opacity-100">
          <CopyButton text={msg.content} />
        </div>
      </div>
    );
  }

  const streaming = msg.status === "streaming";
  const waiting = streaming && !msg.content && !msg.reasoning;
  return (
    <div className="group">
      <div className="mb-1 text-xs text-muted-foreground">{msg.model}</div>
      {msg.reasoning && <Reasoning text={msg.reasoning} thinking={streaming && !msg.content} />}
      {waiting && <Loader2 className="size-4 animate-spin text-muted-foreground" />}
      {msg.content && <Markdown text={msg.content} />}
      {msg.status === "stopped" && (
        <p className="mt-1 flex items-center gap-1 text-xs text-muted-foreground">
          <CircleStop className="size-3.5" />
          已停止生成
        </p>
      )}
      {msg.status === "error" && <ErrorBox msg={msg} canRetry={isLast && !busy} />}
      {!streaming && (
        <div className="mt-1 flex items-center gap-1 text-xs text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100">
          {msg.content && <CopyButton text={msg.content} />}
          {isLast && msg.status !== "error" && selected && (
            <button
              type="button"
              title="重新生成"
              aria-label="重新生成"
              disabled={busy}
              onClick={() => void regenerate(msg.id, selected)}
              className="rounded-md p-1 hover:bg-muted hover:text-foreground disabled:opacity-50"
            >
              <RotateCcw className="size-3.5" />
            </button>
          )}
          {msg.usage && (
            <span className="ml-1">
              输入 {msg.usage.prompt} · 输出 {msg.usage.completion} tokens
            </span>
          )}
        </div>
      )}
    </div>
  );
});

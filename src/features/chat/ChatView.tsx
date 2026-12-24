import { useLayoutEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowUp, Loader2, Square, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/ipc";
import { useChat } from "@/stores/chat";
import { useModels } from "@/stores/models";
import { EffortPicker } from "./EffortPicker";
import { MessageItem } from "./MessageItem";
import { ModelPicker } from "./ModelPicker";

/** 离底部不到这么多像素时，新内容到来自动滚到底 */
const STICK_PX = 80;

/** 虚拟滚动（设计文档 10）：只渲染可见区域附近的消息，长会话打开和滚动都不卡 */
function MessageList() {
  const messages = useChat((s) => s.messages);
  const conversationId = useChat((s) => s.conversationId);
  const loading = useChat((s) => s.loading);
  const loadError = useChat((s) => s.loadError);
  const open = useChat((s) => s.open);
  const ref = useRef<HTMLDivElement>(null);
  const stick = useRef(true);

  const virtualizer = useVirtualizer({
    count: messages.length,
    getScrollElement: () => ref.current,
    estimateSize: () => 160,
    overscan: 6,
    getItemKey: (i) => messages[i].id,
  });
  const totalSize = virtualizer.getTotalSize();

  // 换会话时回到底部
  useLayoutEffect(() => {
    stick.current = true;
  }, [conversationId]);

  // 内容增长或测量出真实高度后，贴底时保持在底部
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [messages, totalSize]);

  if (loadError) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-2 text-sm text-destructive">
        <span>加载消息失败：{loadError}</span>
        <Button size="sm" variant="outline" onClick={() => void open(conversationId)}>
          重试
        </Button>
      </div>
    );
  }
  if (loading) {
    return (
      <div className="flex flex-1 items-center justify-center text-muted-foreground">
        <Loader2 className="size-5 animate-spin" />
      </div>
    );
  }
  if (messages.length === 0) {
    return <div className="flex flex-1 items-center justify-center text-muted-foreground">有什么可以帮你？</div>;
  }
  return (
    <div
      ref={ref}
      className="flex-1 overflow-y-auto"
      onScroll={(e) => {
        const el = e.currentTarget;
        stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < STICK_PX;
      }}
    >
      <div className="mx-auto max-w-3xl px-6 py-6">
        <div className="relative w-full" style={{ height: totalSize }}>
          {virtualizer.getVirtualItems().map((v) => (
            <div
              key={v.key}
              data-index={v.index}
              ref={virtualizer.measureElement}
              className="absolute left-0 top-0 w-full pb-6"
              style={{ transform: `translateY(${v.start}px)` }}
            >
              <MessageItem msg={messages[v.index]} isLast={v.index === messages.length - 1} />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function Composer() {
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const composing = useRef(false);
  const area = useRef<HTMLTextAreaElement>(null);

  // 高度随内容增长（max-h-60 封顶）。WKWebView 不一定支持 field-sizing，用 JS 算
  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight}px`;
  }, [text]);
  const active = useChat((s) => s.active);
  const conversationId = useChat((s) => s.conversationId);
  const { send, stop } = useChat();
  const selected = useModels((s) => s.selected);
  // 只有当前会话在生成时显示"停止"；别的会话在生成时不能发
  const busyHere = active !== null && active.conversationId === conversationId;
  const busyElsewhere = active !== null && !busyHere;
  const canSend = !active && !!selected && text.trim().length > 0;

  function submit() {
    if (!canSend) return;
    const sent = text;
    setText("");
    setError(null);
    send(sent, selected!).catch((e) => {
      // 消息没写进去：还原输入
      setText((t) => (t ? t : sent));
      setError(errorMessage(e));
    });
  }

  const placeholder = !selected
    ? "请先选择模型"
    : busyElsewhere
      ? "另一个对话正在生成，完成后才能发送"
      : "输入消息，Enter 发送，Shift+Enter 换行";

  return (
    <div className="mx-auto w-full max-w-3xl px-6 pb-5">
      {error && (
        <p className="mb-2 flex items-center gap-1.5 text-sm text-destructive">
          <TriangleAlert className="size-4 shrink-0" />
          {error}
        </p>
      )}
      <div className="flex items-end gap-2 rounded-2xl border border-input bg-card px-3 py-2 focus-within:ring-2 focus-within:ring-ring">
        <textarea
          ref={area}
          value={text}
          rows={1}
          placeholder={placeholder}
          onChange={(e) => setText(e.target.value)}
          onCompositionStart={() => (composing.current = true)}
          onCompositionEnd={() => (composing.current = false)}
          onKeyDown={(e) => {
            // 输入法组字时的回车用来上屏，不发送（keyCode 229 兼容部分 WebView）
            if (e.key !== "Enter" || e.shiftKey) return;
            if (composing.current || e.nativeEvent.isComposing || e.keyCode === 229) return;
            e.preventDefault();
            submit();
          }}
          className="max-h-60 min-h-9 flex-1 resize-none bg-transparent py-1.5 text-sm outline-none placeholder:text-muted-foreground"
        />
        {busyHere ? (
          <Button size="icon" variant="outline" title="停止生成" aria-label="停止生成" onClick={stop}>
            <Square className="fill-current" />
          </Button>
        ) : (
          <Button size="icon" title="发送" aria-label="发送" disabled={!canSend} onClick={submit}>
            <ArrowUp />
          </Button>
        )}
      </div>
    </div>
  );
}

/** 聊天区：顶部模型选择器，中间消息，底部输入框 */
export function ChatView() {
  const models = useModels();

  return (
    <div className="flex h-full min-w-0 flex-1 flex-col">
      <header className="flex items-center gap-2 border-b border-border px-4 py-2">
        <ModelPicker />
        <EffortPicker />
      </header>
      {models.error && (
        <div className="flex items-start gap-1.5 border-b border-border bg-destructive/5 px-4 py-2 text-sm text-destructive">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" />
          <span>
            {models.error}
            {!models.groupUnavailable && (
              <button className="ml-2 underline" onClick={() => void models.refresh().catch(() => {})}>
                重试
              </button>
            )}
          </span>
        </div>
      )}
      <MessageList />
      <Composer />
    </div>
  );
}

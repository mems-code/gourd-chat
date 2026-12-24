import { useLayoutEffect, useRef, useState } from "react";
import { ArrowUp, LogOut, MessageSquarePlus, Square, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useAuth } from "@/stores/auth";
import { useChat } from "@/stores/chat";
import { useModels } from "@/stores/models";
import { signOut } from "@/stores/session";
import { MessageItem } from "./MessageItem";
import { ModelPicker } from "./ModelPicker";

/** 离底部不到这么多像素时，新内容到来自动滚到底 */
const STICK_PX = 80;

function MessageList() {
  const messages = useChat((s) => s.messages);
  const ref = useRef<HTMLDivElement>(null);
  const stick = useRef(true);

  useLayoutEffect(() => {
    const el = ref.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [messages]);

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
      <div className="mx-auto flex max-w-3xl flex-col gap-6 px-6 py-6">
        {messages.map((m, i) => (
          <MessageItem key={m.id} msg={m} isLast={i === messages.length - 1} />
        ))}
      </div>
    </div>
  );
}

function Composer() {
  const [text, setText] = useState("");
  const composing = useRef(false);
  const area = useRef<HTMLTextAreaElement>(null);

  // 高度随内容增长（max-h-60 封顶）。WKWebView 不一定支持 field-sizing，用 JS 算
  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight}px`;
  }, [text]);
  const busy = useChat((s) => s.activeRequest !== null);
  const { send, stop } = useChat();
  const selected = useModels((s) => s.selected);
  const canSend = !busy && !!selected && text.trim().length > 0;

  function submit() {
    if (!canSend) return;
    send(text, selected!);
    setText("");
  }

  return (
    <div className="mx-auto w-full max-w-3xl px-6 pb-5">
      <div className="flex items-end gap-2 rounded-2xl border border-input bg-card px-3 py-2 focus-within:ring-2 focus-within:ring-ring">
        <textarea
          ref={area}
          value={text}
          rows={1}
          placeholder={selected ? "输入消息，Enter 发送，Shift+Enter 换行" : "请先选择模型"}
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
        {busy ? (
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

/** 主界面：顶部模型选择器和账号，中间消息，底部输入框。会话列表在 M4 加。 */
export function ChatView() {
  const user = useAuth((s) => s.user);
  const models = useModels();
  const clear = useChat((s) => s.clear);

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-2 border-b border-border px-4 py-2">
        <ModelPicker />
        <Button variant="ghost" size="sm" onClick={clear} title="新对话">
          <MessageSquarePlus />
          新对话
        </Button>
        <span className="ml-auto truncate text-sm text-muted-foreground">{user?.display_name || user?.username}</span>
        <Button variant="ghost" size="icon" title="登出" aria-label="登出" onClick={() => void signOut()}>
          <LogOut />
        </Button>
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

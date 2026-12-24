import { memo, useEffect, useRef, useState } from "react";
import { Check, LogOut, MessageSquarePlus, Pencil, RefreshCw, Search, Trash2, Wallet, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { errorMessage, ipc, type Conversation } from "@/lib/ipc";
import { formatQuota } from "@/lib/quota";
import { cn } from "@/lib/utils";
import { useAuth } from "@/stores/auth";
import { useChat } from "@/stores/chat";
import { useConversations } from "@/stores/conversations";
import { signOut } from "@/stores/session";

const SEARCH_DEBOUNCE_MS = 200;

const ConvItem = memo(function ConvItem({ conv, current, busy }: { conv: Conversation; current: boolean; busy: boolean }) {
  const [mode, setMode] = useState<"view" | "rename" | "confirm">("view");
  const [title, setTitle] = useState(conv.title);
  const [error, setError] = useState<string | null>(null);
  const open = useChat((s) => s.open);

  async function rename() {
    const t = title.trim();
    if (!t || t === conv.title) {
      setMode("view");
      return;
    }
    try {
      await useConversations.getState().rename(conv.id, t);
      setMode("view");
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function remove() {
    const chat = useChat.getState();
    // 删除正在生成的会话：先停止
    if (chat.active?.conversationId === conv.id) chat.stop();
    try {
      await useConversations.getState().remove(conv.id);
      if (useChat.getState().conversationId === conv.id) void useChat.getState().open(null);
    } catch (e) {
      setError(errorMessage(e));
      setMode("view");
    }
  }

  if (mode === "rename") {
    return (
      <div className="px-2 py-1">
        <div className="flex items-center gap-1">
          <Input
            autoFocus
            value={title}
            maxLength={100}
            className="h-8"
            onChange={(e) => setTitle(e.target.value)}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing || e.keyCode === 229) return;
              if (e.key === "Enter") void rename();
              if (e.key === "Escape") setMode("view");
            }}
          />
          <button type="button" title="保存" aria-label="保存" className="rounded p-1 hover:bg-muted" onClick={() => void rename()}>
            <Check className="size-4" />
          </button>
          <button type="button" title="取消" aria-label="取消" className="rounded p-1 hover:bg-muted" onClick={() => setMode("view")}>
            <X className="size-4" />
          </button>
        </div>
        {error && <p className="mt-1 text-xs text-destructive">{error}</p>}
      </div>
    );
  }

  if (mode === "confirm") {
    return (
      <div className="flex items-center gap-1 rounded-md bg-destructive/5 px-3 py-1.5 text-sm">
        <span className="min-w-0 flex-1 truncate text-destructive">删除「{conv.title}」？</span>
        <button type="button" className="rounded px-1.5 py-0.5 text-destructive hover:bg-destructive/10" onClick={() => void remove()}>
          删除
        </button>
        <button type="button" className="rounded px-1.5 py-0.5 hover:bg-muted" onClick={() => setMode("view")}>
          取消
        </button>
      </div>
    );
  }

  return (
    <div
      className={cn(
        "group flex items-center rounded-md text-sm hover:bg-muted",
        current && "bg-muted font-medium text-foreground",
      )}
    >
      <button
        type="button"
        className="min-w-0 flex-1 truncate px-3 py-1.5 text-left"
        title={conv.title}
        aria-current={current ? "page" : undefined}
        onClick={() => void open(conv.id)}
      >
        {busy && <span className="mr-1.5 inline-block size-1.5 animate-pulse rounded-full bg-primary align-middle" />}
        {conv.title}
      </button>
      <div className="hidden shrink-0 items-center pr-1 group-focus-within:flex group-hover:flex">
        <button
          type="button"
          title="重命名"
          aria-label="重命名"
          className="rounded p-1 text-muted-foreground hover:text-foreground"
          onClick={() => {
            setTitle(conv.title);
            setError(null);
            setMode("rename");
          }}
        >
          <Pencil className="size-3.5" />
        </button>
        <button
          type="button"
          title="删除"
          aria-label="删除"
          className="rounded p-1 text-muted-foreground hover:text-destructive"
          onClick={() => setMode("confirm")}
        >
          <Trash2 className="size-3.5" />
        </button>
      </div>
      {error && <span className="sr-only">{error}</span>}
    </div>
  );
});

function SearchBox() {
  const setKeyword = useConversations((s) => s.setKeyword);
  const [value, setValue] = useState("");
  const timer = useRef<number>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <div className="relative">
      <Search className="pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input
        value={value}
        placeholder="搜索会话标题"
        aria-label="搜索会话"
        className="h-8 pl-8"
        onChange={(e) => {
          const v = e.target.value;
          setValue(v);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => setKeyword(v), SEARCH_DEBOUNCE_MS);
        }}
      />
    </div>
  );
}

/** 账号区：名字、余额、充值、登出（设计文档 10） */
function Account() {
  const user = useAuth((s) => s.user);
  const status = useAuth((s) => s.status);
  const refreshUser = useAuth((s) => s.refreshUser);
  const [refreshing, setRefreshing] = useState(false);
  return (
    <div className="border-t border-border p-3">
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-sm font-medium">{user?.display_name || user?.username}</span>
        <Button variant="ghost" size="icon" title="登出" aria-label="登出" onClick={() => void signOut()}>
          <LogOut />
        </Button>
      </div>
      <div className="mt-1 flex items-center gap-1 text-sm text-muted-foreground">
        <span>余额</span>
        <span className="font-medium text-foreground tabular-nums">{user ? formatQuota(user.quota, status) : "-"}</span>
        <button
          type="button"
          title="刷新余额"
          aria-label="刷新余额"
          className="rounded p-1 hover:text-foreground"
          onClick={() => {
            setRefreshing(true);
            void refreshUser().finally(() => setRefreshing(false));
          }}
        >
          <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
        </button>
        <Button
          variant="outline"
          size="sm"
          className="ml-auto h-7"
          onClick={() => void ipc.openWeb("/wallet").catch(() => {})}
        >
          <Wallet />
          充值
        </Button>
      </div>
    </div>
  );
}

export function Sidebar() {
  const items = useConversations((s) => s.items);
  const keyword = useConversations((s) => s.keyword);
  const error = useConversations((s) => s.error);
  const currentId = useChat((s) => s.conversationId);
  const activeConv = useChat((s) => s.active?.conversationId ?? null);
  const open = useChat((s) => s.open);

  return (
    <aside className="flex h-full w-64 shrink-0 flex-col border-r border-border bg-muted/30">
      <div className="flex flex-col gap-2 p-3">
        <Button variant="outline" className="justify-start" onClick={() => void open(null)}>
          <MessageSquarePlus />
          新对话
        </Button>
        <SearchBox />
      </div>
      <nav aria-label="会话列表" className="flex-1 overflow-y-auto px-2 pb-2">
        {error && <p className="px-3 py-2 text-sm text-destructive">{error}</p>}
        {!error && items.length === 0 && (
          <p className="px-3 py-2 text-sm text-muted-foreground">{keyword.trim() ? "没有匹配的会话" : "还没有会话"}</p>
        )}
        {items.map((c) => (
          <ConvItem key={c.id} conv={c} current={c.id === currentId} busy={c.id === activeConv} />
        ))}
      </nav>
      <Account />
    </aside>
  );
}

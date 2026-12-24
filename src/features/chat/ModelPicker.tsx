import { useEffect, useMemo, useRef, useState } from "react";
import { Brain, Check, ChevronDown, Image, Loader2, RefreshCw, Search } from "lucide-react";
import { Input } from "@/components/ui/input";
import { describeModel, groupModels } from "@/lib/models";
import { cn } from "@/lib/utils";
import { ipc } from "@/lib/ipc";
import { useChat } from "@/stores/chat";
import { useConversations } from "@/stores/conversations";
import { useModels } from "@/stores/models";

/** 模型选择器：按厂商分组，支持搜索（设计文档 6.2） */
export function ModelPicker() {
  const { ids, selected, loading, select, refresh } = useModels();
  const [open, setOpen] = useState(false);
  const [keyword, setKeyword] = useState("");
  const rootRef = useRef<HTMLDivElement>(null);
  const groups = useMemo(() => groupModels(ids, keyword), [ids, keyword]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  function choose(id: string) {
    select(id);
    // 记到当前会话上，下次打开这个会话时还用它
    const conv = useChat.getState().conversationId;
    if (conv) {
      void ipc
        .convSetModel(conv, id)
        .then(() => useConversations.getState().load())
        .catch(() => {});
    }
    setOpen(false);
    setKeyword("");
  }

  const current = selected ? describeModel(selected) : null;

  return (
    <div ref={rootRef} className="relative">
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        disabled={ids.length === 0}
        onClick={() => setOpen((v) => !v)}
        className="flex h-9 min-w-56 items-center gap-2 rounded-md border border-input bg-card px-3 text-sm hover:bg-muted disabled:opacity-50"
      >
        <span className="truncate font-medium">{current?.id ?? (loading ? "正在加载模型…" : "没有可用模型")}</span>
        {current && <span className="text-xs text-muted-foreground">{current.vendor}</span>}
        <ChevronDown className="ml-auto size-4 text-muted-foreground" />
      </button>

      {open && (
        <div className="absolute left-0 z-20 mt-1 w-80 rounded-lg border border-border bg-card shadow-lg">
          <div className="flex items-center gap-2 border-b border-border p-2">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input
                autoFocus
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder="搜索模型"
                className="h-8 pl-8"
              />
            </div>
            <button
              type="button"
              title="刷新模型列表"
              disabled={loading}
              onClick={() => void refresh().catch(() => {})}
              className="rounded-md p-1.5 text-muted-foreground hover:bg-muted disabled:opacity-50"
            >
              {loading ? <Loader2 className="size-4 animate-spin" /> : <RefreshCw className="size-4" />}
            </button>
          </div>
          <div role="listbox" className="max-h-80 overflow-y-auto p-1">
            {groups.length === 0 && <p className="px-3 py-6 text-center text-sm text-muted-foreground">没有匹配的模型</p>}
            {groups.map((g) => (
              <div key={g.vendor} className="py-1">
                <p className="px-2 py-1 text-xs font-medium text-muted-foreground">{g.vendor}</p>
                {g.models.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    role="option"
                    aria-selected={m.id === selected}
                    onClick={() => choose(m.id)}
                    className={cn(
                      "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted",
                      m.id === selected && "bg-muted",
                    )}
                  >
                    <span className="truncate">{m.id}</span>
                    <span className="ml-auto flex shrink-0 items-center gap-1 text-muted-foreground">
                      {m.reasoning && <Brain className="size-3.5" aria-label="思考" />}
                      {m.vision && <Image className="size-3.5" aria-label="图片输入" />}
                      {m.id === selected && <Check className="size-4 text-primary" />}
                    </span>
                  </button>
                ))}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

import { useEffect, useRef, useState } from "react";
import { Brain, Check, ChevronDown } from "lucide-react";
import { describeModel, type Effort } from "@/lib/models";
import { cn } from "@/lib/utils";
import { effortOf, useModels } from "@/stores/models";

/** 思考档位选择器（docs/Claude思考档位计划.md）：按模型记住档位，当前模型没有档位时不渲染 */
export function EffortPicker() {
  const selected = useModels((s) => s.selected);
  const efforts = useModels((s) => s.efforts);
  const setEffort = useModels((s) => s.setEffort);
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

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

  const options = selected ? describeModel(selected).efforts : [];
  if (!selected || options.length === 0) return null;
  // 没选过，或者存的档位已经不在表里：显示"默认"，请求里不带档位
  const current = effortOf(efforts, selected);
  const label = current ?? "默认";

  const choose = (effort: Effort | null) => {
    setEffort(selected, effort);
    setOpen(false);
  };

  return (
    <div ref={rootRef} className="relative">
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={`思考档位：${label}`}
        title="思考档位"
        onClick={() => setOpen((v) => !v)}
        className="flex h-9 items-center gap-2 rounded-md border border-input bg-card px-3 text-sm hover:bg-muted"
      >
        <Brain className="size-4 text-muted-foreground" />
        <span className="font-medium">{label}</span>
        <ChevronDown className="size-4 text-muted-foreground" />
      </button>

      {open && (
        <div
          role="listbox"
          aria-label="思考档位"
          className="absolute left-0 z-20 mt-1 w-36 rounded-lg border border-border bg-card p-1 shadow-lg"
        >
          {[null, ...options].map((e) => (
            <button
              key={e ?? "default"}
              type="button"
              role="option"
              aria-selected={e === current}
              onClick={() => choose(e)}
              className={cn(
                "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted",
                e === current && "bg-muted",
              )}
            >
              <span>{e ?? "默认"}</span>
              {e === current && <Check className="ml-auto size-4 text-primary" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

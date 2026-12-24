import { create } from "zustand";
import { errorMessage, ipc, isAppError } from "@/lib/ipc";
import { describeModel, type Effort } from "@/lib/models";

/** 上一次选的模型，新会话默认用它（设计文档 6.2）。非敏感，放 localStorage。 */
const LAST_MODEL_KEY = "gourdchat.lastModel";
/** 每个模型上次选的思考档位，键是模型 ID，所有会话共用。没有键表示默认，请求里不带档位 */
const EFFORTS_KEY = "gourdchat.efforts";

function loadEfforts(): Record<string, Effort> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(EFFORTS_KEY) ?? "{}");
    return v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, Effort>) : {};
  } catch {
    return {};
  }
}

/** 模型实际要发的档位。存的档位不在这个模型的档位表里（比如表改过）时按默认处理，返回 null */
export function effortOf(efforts: Record<string, Effort>, model: string): Effort | null {
  const e = efforts[model];
  return e && describeModel(model).efforts.includes(e) ? e : null;
}

interface ModelsStore {
  ids: string[];
  /** 本机令牌名，例如 GourdChat-1a2b3c4d */
  tokenName: string | null;
  loading: boolean;
  error: string | null;
  /** 服务器没开放分组时为 true，界面提示联系管理员 */
  groupUnavailable: boolean;
  selected: string | null;
  /** 按模型 ID 记住的思考档位，换账号也保留 */
  efforts: Record<string, Effort>;
  /** 登录后调用：先显示缓存，再准备令牌并从服务器刷新 */
  init: () => Promise<void>;
  refresh: () => Promise<void>;
  select: (id: string) => void;
  /** null 表示回到默认 */
  setEffort: (id: string, effort: Effort | null) => void;
  reset: () => void;
}

function pickSelected(ids: string[], current: string | null): string | null {
  if (current && ids.includes(current)) return current;
  const last = localStorage.getItem(LAST_MODEL_KEY);
  if (last && ids.includes(last)) return last;
  return ids[0] ?? null;
}

export const useModels = create<ModelsStore>((set, get) => ({
  ids: [],
  tokenName: null,
  loading: false,
  error: null,
  groupUnavailable: false,
  selected: null,
  efforts: loadEfforts(),
  init: async () => {
    try {
      const cached = await ipc.modelsList(false);
      const ids = cached.map((m) => m.id);
      set({ ids, selected: pickSelected(ids, get().selected) });
    } catch {
      // 缓存读不到不影响后面从服务器拉取
    }
    await get().refresh();
  },
  refresh: async () => {
    set({ loading: true, error: null, groupUnavailable: false });
    try {
      const tokenName = await ipc.relayPrepare();
      const ids = (await ipc.modelsList(true)).map((m) => m.id);
      set({ ids, tokenName, selected: pickSelected(ids, get().selected) });
    } catch (e) {
      set({
        error: errorMessage(e),
        groupUnavailable: isAppError(e) && e.kind === "group_unavailable",
      });
      throw e;
    } finally {
      set({ loading: false });
    }
  },
  select: (id) => {
    localStorage.setItem(LAST_MODEL_KEY, id);
    set({ selected: id });
  },
  setEffort: (id, effort) => {
    const efforts = { ...get().efforts };
    if (effort) efforts[id] = effort;
    else delete efforts[id];
    localStorage.setItem(EFFORTS_KEY, JSON.stringify(efforts));
    set({ efforts });
  },
  reset: () => set({ ids: [], tokenName: null, error: null, groupUnavailable: false, selected: null }),
}));

import { create } from "zustand";
import { errorMessage, ipc, isAppError } from "@/lib/ipc";

/** 上一次选的模型，新会话默认用它（设计文档 6.2）。非敏感，放 localStorage。 */
const LAST_MODEL_KEY = "gourdchat.lastModel";

interface ModelsStore {
  ids: string[];
  /** 本机令牌名，例如 GourdChat-1a2b3c4d */
  tokenName: string | null;
  loading: boolean;
  error: string | null;
  /** 服务器没开放分组时为 true，界面提示联系管理员 */
  groupUnavailable: boolean;
  selected: string | null;
  /** 登录后调用：先显示缓存，再准备令牌并从服务器刷新 */
  init: () => Promise<void>;
  refresh: () => Promise<void>;
  select: (id: string) => void;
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
  reset: () => set({ ids: [], tokenName: null, error: null, groupUnavailable: false, selected: null }),
}));

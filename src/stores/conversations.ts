import { create } from "zustand";
import { errorMessage, ipc, type Conversation } from "@/lib/ipc";

interface ConversationsStore {
  items: Conversation[];
  /** 搜索词，只匹配标题 */
  keyword: string;
  error: string | null;
  load: () => Promise<void>;
  setKeyword: (keyword: string) => void;
  /** 新建后先放进列表，不等重新加载 */
  upsert: (conv: Conversation) => void;
  rename: (id: string, title: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  reset: () => void;
}

let loadSeq = 0;

export const useConversations = create<ConversationsStore>((set, get) => ({
  items: [],
  keyword: "",
  error: null,
  load: async () => {
    // 连续触发时只采用最后一次的结果
    const seq = ++loadSeq;
    try {
      const items = await ipc.convList(get().keyword.trim());
      if (seq === loadSeq) set({ items, error: null });
    } catch (e) {
      if (seq === loadSeq) set({ error: errorMessage(e) });
    }
  },
  setKeyword: (keyword) => {
    set({ keyword });
    void get().load();
  },
  upsert: (conv) => set((s) => ({ items: [conv, ...s.items.filter((c) => c.id !== conv.id)] })),
  rename: async (id, title) => {
    await ipc.convRename(id, title);
    await get().load();
  },
  remove: async (id) => {
    await ipc.convDelete(id);
    set((s) => ({ items: s.items.filter((c) => c.id !== id) }));
  },
  reset: () => {
    loadSeq++;
    set({ items: [], keyword: "", error: null });
  },
}));

import { create } from "zustand";
import { errorMessage, ipc, type ServerStatus, type User } from "@/lib/ipc";

type Phase = "booting" | "signed_out" | "signed_in";

interface AuthStore {
  phase: Phase;
  user: User | null;
  /** 启动恢复失败但不是"会话失效"时的错误，例如断网 */
  bootError: string | null;
  /** 服务器的额度显示参数，余额换算用 */
  status: ServerStatus | null;
  boot: () => Promise<void>;
  signedIn: (user: User) => void;
  logout: () => Promise<void>;
  /** 拉取最新余额。失败时保留旧值 */
  refreshUser: () => Promise<void>;
  loadStatus: () => Promise<void>;
}

export const useAuth = create<AuthStore>((set, get) => ({
  phase: "booting",
  user: null,
  bootError: null,
  status: null,
  boot: async () => {
    set({ phase: "booting", bootError: null });
    try {
      const user = await ipc.authRestore();
      set(user ? { phase: "signed_in", user } : { phase: "signed_out", user: null });
    } catch (e) {
      // 网络错误时钥匙串里的会话还在，登录页提供"重试"
      set({ phase: "signed_out", user: null, bootError: errorMessage(e) });
    }
  },
  signedIn: (user) => set({ phase: "signed_in", user, bootError: null }),
  logout: async () => {
    try {
      await ipc.authLogout();
    } finally {
      set({ phase: "signed_out", user: null });
    }
  },
  refreshUser: async () => {
    if (get().phase !== "signed_in") return;
    try {
      const user = await ipc.userSelf();
      if (get().phase === "signed_in" && get().user?.id === user.id) set({ user });
    } catch {
      // 余额刷新失败不影响使用；会话失效由聊天和模型列表处理
    }
  },
  loadStatus: async () => {
    try {
      set({ status: (await ipc.serverStatus()).status });
    } catch {
      // 拿不到时按 new-api 默认值（美元、500000）显示
    }
  },
}));

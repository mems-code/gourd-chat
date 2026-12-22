import { create } from "zustand";
import { errorMessage, ipc, type User } from "@/lib/ipc";

type Phase = "booting" | "signed_out" | "signed_in";

interface AuthStore {
  phase: Phase;
  user: User | null;
  /** 启动恢复失败但不是"会话失效"时的错误，例如断网 */
  bootError: string | null;
  boot: () => Promise<void>;
  signedIn: (user: User) => void;
  logout: () => Promise<void>;
}

export const useAuth = create<AuthStore>((set) => ({
  phase: "booting",
  user: null,
  bootError: null,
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
}));

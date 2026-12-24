import { useEffect } from "react";
import { Loader2 } from "lucide-react";
import { LoginPage } from "@/features/auth/LoginPage";
import { ChatView } from "@/features/chat/ChatView";
import { Sidebar } from "@/features/sidebar/Sidebar";
import { isAppError } from "@/lib/ipc";
import { useAuth } from "@/stores/auth";
import { useConversations } from "@/stores/conversations";
import { useModels } from "@/stores/models";
import { signOut } from "@/stores/session";

export default function App() {
  const phase = useAuth((s) => s.phase);
  const boot = useAuth((s) => s.boot);

  useEffect(() => {
    void boot();
  }, [boot]);

  if (phase === "booting") {
    return (
      <div className="flex h-full items-center justify-center text-muted-foreground">
        <Loader2 className="size-5 animate-spin" />
      </div>
    );
  }
  return phase === "signed_in" ? <Main /> : <LoginPage />;
}

/** 进入主界面：加载会话列表和余额换算参数；先显示缓存的模型，再准备令牌并刷新 */
function Main() {
  useEffect(() => {
    void useConversations.getState().load();
    void useAuth.getState().loadStatus();
    void useAuth.getState().refreshUser();
    // 从浏览器充值回来时刷新余额
    const onFocus = () => void useAuth.getState().refreshUser();
    window.addEventListener("focus", onFocus);
    useModels
      .getState()
      .init()
      .catch(async (e) => {
        if (isAppError(e) && e.kind === "unauthenticated") await signOut();
      });
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  return (
    <div className="flex h-full">
      <Sidebar />
      <ChatView />
    </div>
  );
}

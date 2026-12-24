import { useEffect } from "react";
import { Loader2 } from "lucide-react";
import { LoginPage } from "@/features/auth/LoginPage";
import { ChatView } from "@/features/chat/ChatView";
import { isAppError } from "@/lib/ipc";
import { useAuth } from "@/stores/auth";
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

/** 进入主界面时先显示缓存的模型，再准备令牌并刷新 */
function Main() {
  useEffect(() => {
    useModels
      .getState()
      .init()
      .catch(async (e) => {
        if (isAppError(e) && e.kind === "unauthenticated") await signOut();
      });
  }, []);
  return <ChatView />;
}

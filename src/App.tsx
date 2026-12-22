import { useEffect, useState } from "react";
import { Loader2, LogOut, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { LoginPage } from "@/features/auth/LoginPage";
import { errorMessage, ipc, isAppError } from "@/lib/ipc";
import { useAuth } from "@/stores/auth";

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
  return phase === "signed_in" ? <MainPlaceholder /> : <LoginPage />;
}

/** M1 的主界面占位：显示账号信息，用"刷新账号信息"验证访问令牌过期后的自动刷新 */
function MainPlaceholder() {
  const { user, signedIn, logout } = useAuth();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  async function refreshSelf() {
    setBusy(true);
    setMessage(null);
    try {
      signedIn(await ipc.userSelf());
      setMessage("已更新");
    } catch (e) {
      if (isAppError(e) && e.kind === "unauthenticated") {
        await logout();
        return;
      }
      setMessage(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex h-full flex-col items-center justify-center gap-4">
      <p className="text-lg">
        已登录：<span className="font-semibold">{user?.display_name || user?.username}</span>
      </p>
      <p className="text-sm text-muted-foreground">
        用户 ID {user?.id} · 分组 {user?.group || "default"} · 剩余额度 {user?.quota}
      </p>
      <div className="flex gap-2">
        <Button variant="outline" disabled={busy} onClick={() => void refreshSelf()}>
          <RefreshCw className={busy ? "animate-spin" : undefined} />
          刷新账号信息
        </Button>
        <Button variant="outline" onClick={() => void logout()}>
          <LogOut />
          登出
        </Button>
      </div>
      {message && <p className="text-sm text-muted-foreground">{message}</p>}
    </div>
  );
}

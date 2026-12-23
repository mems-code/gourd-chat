import { useEffect, useState } from "react";
import { KeyRound, Loader2, LogOut, RefreshCw, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { LoginPage } from "@/features/auth/LoginPage";
import { ModelPicker } from "@/features/chat/ModelPicker";
import { errorMessage, ipc, isAppError } from "@/lib/ipc";
import { useAuth } from "@/stores/auth";
import { useModels } from "@/stores/models";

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

/** M2 的主界面占位：账号信息、本机令牌、模型选择器。聊天界面在 M3 替换。 */
function MainPlaceholder() {
  const { user, signedIn, logout } = useAuth();
  const models = useModels();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    useModels
      .getState()
      .init()
      .catch(async (e) => {
        if (isAppError(e) && e.kind === "unauthenticated") await signOut();
      });
    // 只在进入主界面时执行一次
  }, []);

  async function signOut() {
    useModels.getState().reset();
    await logout();
  }

  async function refreshSelf() {
    setBusy(true);
    setMessage(null);
    try {
      signedIn(await ipc.userSelf());
      setMessage("已更新");
    } catch (e) {
      if (isAppError(e) && e.kind === "unauthenticated") {
        await signOut();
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

      <ModelPicker />
      <p className="flex items-center gap-1.5 text-sm text-muted-foreground">
        <KeyRound className="size-4" />
        {models.tokenName ? `本机令牌 ${models.tokenName} · ${models.ids.length} 个模型` : "正在准备本机令牌…"}
      </p>
      {models.error && (
        <p className="flex max-w-md items-start gap-1.5 text-sm text-destructive">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" />
          <span>
            {models.error}
            {!models.groupUnavailable && (
              <button className="ml-2 underline" onClick={() => void models.refresh().catch(() => {})}>
                重试
              </button>
            )}
          </span>
        </p>
      )}

      <div className="flex gap-2">
        <Button variant="outline" disabled={busy} onClick={() => void refreshSelf()}>
          <RefreshCw className={busy ? "animate-spin" : undefined} />
          刷新账号信息
        </Button>
        <Button variant="outline" onClick={() => void signOut()}>
          <LogOut />
          登出
        </Button>
      </div>
      {message && <p className="text-sm text-muted-foreground">{message}</p>}
    </div>
  );
}

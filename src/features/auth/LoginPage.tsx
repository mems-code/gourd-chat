import { useEffect, useState } from "react";
import { ExternalLink, Loader2, Server } from "lucide-react";
import logo from "@/assets/logo.png";
import { Button } from "@/components/ui/button";
import { errorMessage, ipc, type ServerStatus } from "@/lib/ipc";
import { useAuth } from "@/stores/auth";
import { AuthBackdrop } from "./AuthBackdrop";
import { ServerForm } from "./ServerForm";

type ServerState =
  | { state: "loading" }
  | { state: "unset" }
  | { state: "error"; origin: string | null; message: string }
  | { state: "ready"; origin: string; status: ServerStatus };

export function LoginPage() {
  const { bootError, boot, signedIn } = useAuth();
  const [server, setServer] = useState<ServerState>({ state: "loading" });
  const [editingServer, setEditingServer] = useState(false);
  const [waiting, setWaiting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function loadStatus() {
    setServer({ state: "loading" });
    const origin = await ipc.serverGet();
    if (!origin) {
      setServer({ state: "unset" });
      return;
    }
    try {
      const res = await ipc.serverStatus();
      setServer({ state: "ready", origin: res.origin, status: res.status });
    } catch (e) {
      setServer({ state: "error", origin, message: errorMessage(e) });
    }
  }

  useEffect(() => {
    void loadStatus();
  }, []);

  async function login() {
    if (waiting) return;
    setWaiting(true);
    setError(null);
    try {
      signedIn(await ipc.authBrowserLogin());
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setWaiting(false);
    }
  }

  const status = server.state === "ready" ? server.status : null;
  const origin = server.state === "ready" || server.state === "error" ? server.origin : null;
  const showServerForm = server.state === "unset" || editingServer;

  return (
    <div className="gourd-auth relative isolate flex h-full items-center justify-center overflow-auto bg-background p-6">
      <AuthBackdrop />
      <div className="w-full max-w-sm">
        <div className="mb-8 flex flex-col items-center gap-3 text-center">
          <img src={logo} alt="" className="size-16" />
          <h1 className="text-xl font-semibold">{status?.system_name || "GourdChat"}</h1>
        </div>

        {showServerForm ? (
          <ServerForm
            initial={origin ?? ""}
            onCancel={server.state === "unset" ? undefined : () => setEditingServer(false)}
            onSaved={() => {
              setEditingServer(false);
              setError(null);
              void loadStatus();
            }}
          />
        ) : waiting ? (
          <div className="flex flex-col items-center gap-4 text-center">
            <Loader2 className="size-6 animate-spin text-muted-foreground" />
            <p className="text-sm">已在浏览器中打开，请在网页上确认登录</p>
            <div className="flex gap-2">
              <Button variant="outline" onClick={() => void ipc.authBrowserReopen().catch((e) => setError(errorMessage(e)))}>
                <ExternalLink />
                重新打开浏览器
              </Button>
              <Button variant="ghost" onClick={() => void ipc.authBrowserCancel()}>
                取消
              </Button>
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-4">
            {bootError && (
              <Notice>
                恢复登录失败：{bootError}
                <Button variant="link" size="sm" className="h-auto px-1" onClick={() => void boot()}>
                  重试
                </Button>
              </Notice>
            )}
            {server.state === "error" && <Notice>无法连接服务器：{server.message}</Notice>}
            {error && <p className="text-center text-sm text-destructive">{error}</p>}

            <Button disabled={!status} onClick={() => void login()}>
              <ExternalLink />
              在浏览器中登录
            </Button>

            {status?.register_enabled && (
              <p className="text-center text-sm text-muted-foreground">
                还没有账号？
                <Button variant="link" size="sm" className="h-auto px-1" onClick={() => void ipc.openWeb("/sign-up")}>
                  去网页注册
                </Button>
              </p>
            )}
          </div>
        )}

        {!showServerForm && !waiting && (
          <div className="mt-8 flex items-center justify-center gap-1 text-xs text-muted-foreground">
            <Server className="size-3.5" />
            <span className="max-w-56 truncate">{origin ?? "未设置服务器"}</span>
            <Button variant="link" size="sm" className="h-auto px-1 text-xs" onClick={() => setEditingServer(true)}>
              修改
            </Button>
            {server.state === "error" && (
              <Button variant="link" size="sm" className="h-auto px-1 text-xs" onClick={() => void loadStatus()}>
                重试
              </Button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function Notice({ children }: { children: React.ReactNode }) {
  return <div className="rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground">{children}</div>;
}

import { useEffect, useState, type FormEvent } from "react";
import { Loader2, Server } from "lucide-react";
import logo from "@/assets/logo.png";
import { Button } from "@/components/ui/button";
import { Input, Label } from "@/components/ui/input";
import { errorMessage, ipc, type ServerStatus } from "@/lib/ipc";
import { useAuth } from "@/stores/auth";
import { ServerForm } from "./ServerForm";
import { VerifyForm } from "./VerifyForm";

type ServerState =
  | { state: "loading" }
  | { state: "unset" }
  | { state: "error"; origin: string | null; message: string }
  | { state: "ready"; origin: string; status: ServerStatus };

export function LoginPage() {
  const { bootError, boot, signedIn } = useAuth();
  const [server, setServer] = useState<ServerState>({ state: "loading" });
  const [editingServer, setEditingServer] = useState(false);
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [flow, setFlow] = useState<{ token: string; expiresAt: number } | null>(null);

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

  async function onSubmit(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const res = await ipc.authLogin(username, password);
      if (res.type === "logged_in") signedIn(res.user);
      else setFlow({ token: res.flow_token, expiresAt: res.expires_at });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const status = server.state === "ready" ? server.status : null;
  const origin = server.state === "ready" || server.state === "error" ? server.origin : null;
  const showServerForm = server.state === "unset" || editingServer;

  return (
    <div className="flex h-full items-center justify-center p-6">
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
              setFlow(null);
              void loadStatus();
            }}
          />
        ) : flow ? (
          <VerifyForm
            flowToken={flow.token}
            expiresAt={flow.expiresAt}
            onSuccess={signedIn}
            onBack={(message) => {
              setFlow(null);
              setPassword("");
              setError(message ?? null);
            }}
          />
        ) : (
          <form onSubmit={onSubmit} className="flex flex-col gap-4">
            {bootError && (
              <Notice>
                恢复登录失败：{bootError}
                <Button variant="link" size="sm" className="h-auto px-1" onClick={() => void boot()}>
                  重试
                </Button>
              </Notice>
            )}
            {server.state === "error" && <Notice>无法连接服务器：{server.message}</Notice>}
            {status && !status.password_login_enabled && <Notice>当前服务器未开放密码登录</Notice>}

            <div className="flex flex-col gap-2">
              <Label htmlFor="username">用户名</Label>
              <Input
                id="username"
                autoComplete="username"
                autoFocus
                value={username}
                onChange={(e) => setUsername(e.target.value)}
              />
            </div>
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <Label htmlFor="password">密码</Label>
                <Button variant="link" size="sm" className="h-auto px-0" onClick={() => void ipc.openWeb("/forgot-password")}>
                  忘记密码
                </Button>
              </div>
              <Input
                id="password"
                type="password"
                autoComplete="current-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </div>

            {error && <p className="text-sm text-destructive">{error}</p>}

            <Button type="submit" disabled={busy || !status?.password_login_enabled || !username || !password}>
              {busy && <Loader2 className="animate-spin" />}
              {busy && status?.turnstile_check ? "请在弹出的窗口中完成人机验证" : "登录"}
            </Button>

            {status?.register_enabled && (
              <p className="text-center text-sm text-muted-foreground">
                还没有账号？
                <Button variant="link" size="sm" className="h-auto px-1" onClick={() => void ipc.openWeb("/sign-up")}>
                  去网页注册
                </Button>
              </p>
            )}
          </form>
        )}

        {!showServerForm && (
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

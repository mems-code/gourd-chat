import { useState, type FormEvent } from "react";
import { Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input, Label } from "@/components/ui/input";
import { errorMessage, ipc, type User } from "@/lib/ipc";

interface Props {
  flowToken: string;
  /** Unix 秒 */
  expiresAt: number;
  onSuccess: (user: User) => void;
  /** 返回账号密码页，可带一条提示 */
  onBack: (message?: string) => void;
}

export function VerifyForm({ flowToken, expiresAt, onSuccess, onBack }: Props) {
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function onSubmit(e: FormEvent) {
    e.preventDefault();
    if (expiresAt > 0 && Date.now() / 1000 > expiresAt) {
      onBack("两步验证已超时，请重新登录");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      onSuccess(await ipc.authVerify(flowToken, code));
    } catch (err) {
      setError(errorMessage(err));
      setCode("");
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={onSubmit} className="flex flex-col gap-4">
      <div className="flex flex-col gap-2">
        <Label htmlFor="code">两步验证码</Label>
        <Input
          id="code"
          autoFocus
          inputMode="numeric"
          autoComplete="one-time-code"
          placeholder="验证器中的 6 位数字，或备用码"
          value={code}
          onChange={(e) => setCode(e.target.value)}
        />
      </div>
      {error && <p className="text-sm text-destructive">{error}</p>}
      <Button type="submit" disabled={busy || !code.trim()}>
        {busy && <Loader2 className="animate-spin" />}
        验证
      </Button>
      <Button variant="ghost" onClick={() => onBack()}>
        返回
      </Button>
    </form>
  );
}

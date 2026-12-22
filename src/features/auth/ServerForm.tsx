import { useState, type FormEvent } from "react";
import { Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input, Label } from "@/components/ui/input";
import { errorMessage, ipc } from "@/lib/ipc";

interface Props {
  initial: string;
  onSaved: () => void;
  /** 首次设置时不提供取消 */
  onCancel?: () => void;
}

export function ServerForm({ initial, onSaved, onCancel }: Props) {
  const [url, setUrl] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function onSubmit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await ipc.serverSet(url);
      onSaved();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={onSubmit} className="flex flex-col gap-4">
      <div className="flex flex-col gap-2">
        <Label htmlFor="server">服务器地址</Label>
        <Input
          id="server"
          autoFocus
          placeholder="https://api.example.com"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
        />
      </div>
      {error && <p className="text-sm text-destructive">{error}</p>}
      <Button type="submit" disabled={busy || !url.trim()}>
        {busy && <Loader2 className="animate-spin" />}
        保存
      </Button>
      {onCancel && (
        <Button variant="ghost" onClick={onCancel}>
          取消
        </Button>
      )}
    </form>
  );
}

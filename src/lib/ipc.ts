import { Channel, invoke } from "@tauri-apps/api/core";
import type { Effort } from "@/lib/models";

export type ErrorKind =
  | "network"
  | "api"
  | "unauthenticated"
  | "invalid_input"
  | "login_cancelled"
  | "login_timeout"
  | "unsupported"
  | "keyring"
  | "token_invalid"
  | "group_unavailable"
  | "internal";

/** Rust AppError 序列化后的形状 */
export interface AppError {
  kind: ErrorKind;
  message: string;
}

export function isAppError(e: unknown): e is AppError {
  return typeof e === "object" && e !== null && "kind" in e && "message" in e;
}

export function errorMessage(e: unknown): string {
  if (isAppError(e)) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

export interface User {
  id: number;
  username: string;
  display_name: string;
  role: number;
  group: string;
  quota: number;
  used_quota: number;
}

export interface ServerStatus {
  system_name: string;
  logo: string;
  register_enabled: boolean;
  quota_per_unit: number;
  display_in_currency: boolean;
  quota_display_type: string;
  custom_currency_symbol: string;
  custom_currency_exchange_rate: number;
  usd_exchange_rate: number;
}

export interface ModelInfo {
  id: string;
  owned_by: string;
}

export interface Conversation {
  id: string;
  title: string;
  model_id: string | null;
  created_at: number;
  updated_at: number;
}

export type Part = { type: "reasoning"; text: string } | { type: "text"; text: string };

/** 本地数据库里的消息（设计文档 8） */
export interface StoredMessage {
  id: string;
  role: "user" | "assistant";
  parts: Part[];
  model_id: string | null;
  status: "streaming" | "complete" | "stopped" | "error";
  error: { kind: string; message: string } | null;
  usage: { prompt: number; completion: number } | null;
  created_at: number;
}

/** 聊天错误分类（设计文档 7.3），和 Rust relay::chat::ErrorKind 一一对应 */
export type ChatErrorKind =
  | "token_invalid"
  | "quota_insufficient"
  | "group_unavailable"
  | "rate_limited"
  | "bad_request"
  | "upstream"
  | "network"
  | "unauthenticated"
  | "internal";

/** 第一个事件是 started（消息已写库）；每次请求以 done、stopped、error 之一结束 */
export type ChatEvent =
  | { type: "started"; user_message_id: string | null; assistant_message_id: string; title_changed: boolean }
  | { type: "reasoning"; text: string }
  | { type: "delta"; text: string }
  | { type: "usage"; prompt: number; completion: number }
  | { type: "done"; finish_reason: string | null }
  | { type: "stopped" }
  | { type: "error"; kind: ChatErrorKind; message: string };

export const ipc = {
  serverGet: () => invoke<string | null>("server_get"),
  serverSet: (url: string) => invoke<string>("server_set", { url }),
  serverStatus: () => invoke<{ origin: string; status: ServerStatus }>("server_status"),
  /** 打开浏览器授权，一直等到网页上确认、取消或超时才返回 */
  authBrowserLogin: () => invoke<User>("auth_browser_login"),
  authBrowserCancel: () => invoke<void>("auth_browser_cancel"),
  authBrowserReopen: () => invoke<void>("auth_browser_reopen"),
  authRestore: () => invoke<User | null>("auth_restore"),
  authLogout: () => invoke<void>("auth_logout"),
  userSelf: () => invoke<User>("user_self"),
  /** 准备本机令牌，返回令牌名 */
  relayPrepare: () => invoke<string>("relay_prepare"),
  /** refresh=false 读本地缓存，true 从服务器拉取 */
  modelsList: (refresh: boolean) => invoke<ModelInfo[]>("models_list", { refresh }),
  openWeb: (path: string) => invoke<void>("open_web", { path }),
  /** 用系统浏览器打开消息里的链接，只接受 http(s) */
  openExternal: (url: string) => invoke<void>("open_external", { url }),
  /**
   * 流式聊天：effort 为 null 时请求里不带思考档位；text 为 null 表示对最后一条用户消息重新生成。
   * 事件走 onEvent，生成结束后 Promise 才完成
   */
  chatSend: (
    requestId: string,
    conversationId: string,
    model: string,
    effort: Effort | null,
    text: string | null,
    onEvent: (e: ChatEvent) => void,
  ) => {
    const channel = new Channel<ChatEvent>();
    channel.onmessage = onEvent;
    return invoke<void>("chat_send", { requestId, conversationId, model, effort, text, onEvent: channel });
  },
  chatCancel: (requestId: string) => invoke<void>("chat_cancel", { requestId }),
  /** 当前账号的会话，keyword 只匹配标题 */
  convList: (keyword?: string) => invoke<Conversation[]>("conv_list", { keyword: keyword || null }),
  convCreate: (modelId: string | null) => invoke<Conversation>("conv_create", { modelId }),
  convRename: (id: string, title: string) => invoke<void>("conv_rename", { id, title }),
  convSetModel: (id: string, modelId: string) => invoke<void>("conv_set_model", { id, modelId }),
  convDelete: (id: string) => invoke<void>("conv_delete", { id }),
  msgList: (conversationId: string) => invoke<StoredMessage[]>("msg_list", { conversationId }),
  msgDelete: (id: string) => invoke<void>("msg_delete", { id }),
};

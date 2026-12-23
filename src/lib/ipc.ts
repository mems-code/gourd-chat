import { invoke } from "@tauri-apps/api/core";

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
}

export interface ModelInfo {
  id: string;
  owned_by: string;
}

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
};

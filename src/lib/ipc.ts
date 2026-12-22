import { invoke } from "@tauri-apps/api/core";

export type ErrorKind =
  | "network"
  | "api"
  | "unauthenticated"
  | "invalid_input"
  | "password_login_disabled"
  | "turnstile_cancelled"
  | "turnstile_unavailable"
  | "passkey_only"
  | "keyring"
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
  password_login_enabled: boolean;
  password_login_encryption_enabled: boolean;
  register_enabled: boolean;
  turnstile_check: boolean;
  quota_per_unit: number;
  display_in_currency: boolean;
  quota_display_type: string;
  custom_currency_symbol: string;
  custom_currency_exchange_rate: number;
}

export type LoginResult =
  | { type: "logged_in"; user: User }
  | { type: "need_verify"; flow_token: string; expires_at: number };

export const ipc = {
  serverGet: () => invoke<string | null>("server_get"),
  serverSet: (url: string) => invoke<string>("server_set", { url }),
  serverStatus: () => invoke<{ origin: string; status: ServerStatus }>("server_status"),
  authLogin: (username: string, password: string) =>
    invoke<LoginResult>("auth_login", { username, password }),
  authVerify: (flowToken: string, code: string) =>
    invoke<User>("auth_verify", { flowToken, code }),
  authRestore: () => invoke<User | null>("auth_restore"),
  authLogout: () => invoke<void>("auth_logout"),
  userSelf: () => invoke<User>("user_self"),
  openWeb: (path: string) => invoke<void>("open_web", { path }),
};

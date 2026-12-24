import { useAuth } from "@/stores/auth";
import { useChat } from "@/stores/chat";
import { useModels } from "@/stores/models";

/** 登出并清掉内存里和账号相关的状态 */
export async function signOut() {
  useChat.getState().clear();
  useModels.getState().reset();
  await useAuth.getState().logout();
}

import { create } from "zustand";
import { errorMessage, ipc, isAppError, type ChatErrorKind, type ChatEvent, type ChatMessage } from "@/lib/ipc";
import { signOut } from "@/stores/session";
import { useModels } from "@/stores/models";

export type MsgStatus = "streaming" | "complete" | "stopped" | "error";

export interface ChatError {
  kind: ChatErrorKind | "invalid_input";
  message: string;
}

export interface Msg {
  id: string;
  role: "user" | "assistant";
  content: string;
  /** 思考内容，只显示，不回传给模型（设计文档 7.1） */
  reasoning: string;
  /** 助手消息由哪个模型生成 */
  model?: string;
  status: MsgStatus;
  error?: ChatError;
  usage?: { prompt: number; completion: number };
}

interface ChatStore {
  /** M3 只在内存里保存当前对话，M4 改为 SQLite 持久化 */
  messages: Msg[];
  /** 正在生成的请求 ID */
  activeRequest: string | null;
  send: (text: string, model: string) => void;
  stop: () => void;
  /** 删除这条助手消息（及之后的消息），用当前模型重新请求 */
  regenerate: (id: string, model: string) => void;
  clear: () => void;
}

/** 发给模型的历史：去掉出错的回答和空回答，停止生成的部分回答保留 */
function toHistory(messages: Msg[]): ChatMessage[] {
  return messages
    .filter((m) => m.role === "user" || ((m.status === "complete" || m.status === "stopped") && m.content.trim()))
    .map((m) => ({ role: m.role, content: m.content }));
}

export const useChat = create<ChatStore>((set, get) => {
  const update = (id: string, f: (m: Msg) => Msg) =>
    set((s) => ({ messages: s.messages.map((m) => (m.id === id ? f(m) : m)) }));

  function run(assistantId: string, model: string, history: ChatMessage[]) {
    const requestId = crypto.randomUUID();
    set({ activeRequest: requestId });

    // 增量先进缓冲区，每帧最多更新一次状态（设计文档 7.2）
    let text = "";
    let reasoning = "";
    let frame = 0;
    let finished = false;
    const flush = () => {
      frame = 0;
      if (!text && !reasoning) return;
      const t = text;
      const r = reasoning;
      text = "";
      reasoning = "";
      update(assistantId, (m) => ({ ...m, content: m.content + t, reasoning: m.reasoning + r }));
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(flush);
    };
    const finish = (patch: Partial<Msg>) => {
      if (finished) return;
      finished = true;
      if (frame) cancelAnimationFrame(frame);
      flush();
      update(assistantId, (m) => ({ ...m, ...patch }));
      if (get().activeRequest === requestId) set({ activeRequest: null });
      if (patch.error) void afterError(patch.error);
    };

    const onEvent = (e: ChatEvent) => {
      switch (e.type) {
        case "reasoning":
          reasoning += e.text;
          schedule();
          break;
        case "delta":
          text += e.text;
          schedule();
          break;
        case "usage":
          update(assistantId, (m) => ({ ...m, usage: { prompt: e.prompt, completion: e.completion } }));
          break;
        case "done":
          finish({ status: "complete" });
          break;
        case "stopped":
          finish({ status: "stopped" });
          break;
        case "error":
          finish({ status: "error", error: { kind: e.kind, message: e.message } });
          break;
      }
    };

    ipc
      .chatSend(requestId, model, history, onEvent)
      .then(() => {
        // 正常情况下结束事件已经到了；万一丢失，不让消息一直停在"生成中"
        setTimeout(() => finish({ status: "error", error: { kind: "network", message: "连接意外中断" } }), 1000);
      })
      .catch((e) => {
        const kind = isAppError(e) && e.kind === "invalid_input" ? "invalid_input" : "internal";
        finish({ status: "error", error: { kind, message: errorMessage(e) } });
      });
  }

  return {
    messages: [],
    activeRequest: null,
    send: (text, model) => {
      if (get().activeRequest) return;
      const user: Msg = { id: crypto.randomUUID(), role: "user", content: text, reasoning: "", status: "complete" };
      const assistant: Msg = {
        id: crypto.randomUUID(),
        role: "assistant",
        content: "",
        reasoning: "",
        model,
        status: "streaming",
      };
      const messages = [...get().messages, user];
      set({ messages: [...messages, assistant] });
      run(assistant.id, model, toHistory(messages));
    },
    stop: () => {
      const id = get().activeRequest;
      if (id) void ipc.chatCancel(id);
    },
    regenerate: (id, model) => {
      if (get().activeRequest) return;
      const index = get().messages.findIndex((m) => m.id === id);
      if (index < 0) return;
      const before = get().messages.slice(0, index);
      const assistant: Msg = {
        id: crypto.randomUUID(),
        role: "assistant",
        content: "",
        reasoning: "",
        model,
        status: "streaming",
      };
      set({ messages: [...before, assistant] });
      run(assistant.id, model, toHistory(before));
    },
    clear: () => {
      get().stop();
      set({ messages: [], activeRequest: null });
    },
  };
});

/** 出错后的自动处理（设计文档 7.3） */
async function afterError(error: ChatError) {
  if (error.kind === "unauthenticated") {
    await signOut();
  } else if (error.kind === "bad_request") {
    // 模型不存在、参数错误：模型列表可能已经过期
    await useModels.getState().refresh().catch(() => {});
  }
}

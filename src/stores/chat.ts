import { create } from "zustand";
import { errorMessage, ipc, isAppError, type ChatErrorKind, type ChatEvent, type StoredMessage } from "@/lib/ipc";
import { signOut } from "@/stores/session";
import { useAuth } from "@/stores/auth";
import { useConversations } from "@/stores/conversations";
import { effortOf, useModels } from "@/stores/models";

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
  /** 当前会话。null 表示还没发消息的新对话，发第一条消息时才建会话 */
  conversationId: string | null;
  messages: Msg[];
  loading: boolean;
  loadError: string | null;
  /** 正在生成的请求。同一时间只有一个 */
  active: { requestId: string; conversationId: string } | null;
  /** 打开会话，null 为新对话 */
  open: (id: string | null) => Promise<void>;
  /** 消息写库成功后 resolve；没写进去就失败时 reject，输入框据此还原文字 */
  send: (text: string, model: string) => Promise<void>;
  stop: () => void;
  /** 删除最后这条助手消息，用当前模型重新请求 */
  regenerate: (id: string, model: string) => Promise<void>;
  reset: () => void;
}

function fromStored(m: StoredMessage): Msg {
  const pick = (type: "text" | "reasoning") =>
    m.parts
      .filter((p) => p.type === type)
      .map((p) => p.text)
      .join("");
  return {
    id: m.id,
    role: m.role,
    content: pick("text"),
    reasoning: pick("reasoning"),
    model: m.model_id ?? undefined,
    status: m.status,
    error: m.error ? { kind: m.error.kind as ChatErrorKind, message: m.error.message } : undefined,
    usage: m.usage ?? undefined,
  };
}

function placeholder(role: Msg["role"], content: string, model?: string): Msg {
  return {
    id: `tmp-${crypto.randomUUID()}`,
    role,
    content,
    reasoning: "",
    model,
    status: role === "user" ? "complete" : "streaming",
  };
}

export const useChat = create<ChatStore>((set, get) => {
  /** 只改当前打开的会话里的消息；切到别的会话后事件照收，回答由 Rust 继续写库 */
  const update = (conversationId: string, id: string, f: (m: Msg) => Msg) => {
    if (get().conversationId !== conversationId) return;
    set((s) => ({ messages: s.messages.map((m) => (m.id === id ? f(m) : m)) }));
  };

  async function load(id: string) {
    const messages = (await ipc.msgList(id)).map(fromStored);
    if (get().conversationId === id) set({ messages, loading: false, loadError: null });
  }

  /** 发起一次生成。界面上已经放好了占位消息 */
  function run(conversationId: string, model: string, text: string | null, userTmp: string | null, assistantTmp: string) {
    const requestId = crypto.randomUUID();
    set({ active: { requestId, conversationId } });

    let assistantId = assistantTmp;
    // 累计全文，每帧最多更新一次状态（设计文档 7.2）。用全文覆盖而不是追加，
    // 切走再切回来时，从数据库读到的部分内容会被完整内容替换
    let fullText = "";
    let fullReasoning = "";
    let frame = 0;
    let started = false;
    let finished = false;
    let resolveStart!: () => void;
    let rejectStart!: (e: unknown) => void;
    const startPromise = new Promise<void>((res, rej) => {
      resolveStart = res;
      rejectStart = rej;
    });

    const flush = () => {
      frame = 0;
      const t = fullText;
      const r = fullReasoning;
      update(conversationId, assistantId, (m) => ({ ...m, content: t, reasoning: r }));
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(flush);
    };
    const finish = (patch: Partial<Msg>) => {
      if (finished) return;
      finished = true;
      if (frame) cancelAnimationFrame(frame);
      flush();
      update(conversationId, assistantId, (m) => ({ ...m, ...patch }));
      if (get().active?.requestId === requestId) set({ active: null });
      void useAuth.getState().refreshUser();
      if (patch.error) void afterError(patch.error);
    };

    const onEvent = (e: ChatEvent) => {
      switch (e.type) {
        case "started":
          started = true;
          if (get().conversationId === conversationId) {
            set((s) => ({
              messages: s.messages.map((m) =>
                m.id === assistantTmp
                  ? { ...m, id: e.assistant_message_id }
                  : m.id === userTmp && e.user_message_id
                    ? { ...m, id: e.user_message_id }
                    : m,
              ),
            }));
          }
          assistantId = e.assistant_message_id;
          void useConversations.getState().load();
          resolveStart();
          break;
        case "reasoning":
          fullReasoning += e.text;
          schedule();
          break;
        case "delta":
          fullText += e.text;
          schedule();
          break;
        case "usage":
          update(conversationId, assistantId, (m) => ({ ...m, usage: { prompt: e.prompt, completion: e.completion } }));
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

    // 发送和重新生成都走这里，用这个模型记住的档位
    const effort = effortOf(useModels.getState().efforts, model);
    ipc
      .chatSend(requestId, conversationId, model, effort, text, onEvent)
      .then(() => {
        // 正常情况下结束事件已经到了；万一丢失，按数据库里的最终状态显示
        setTimeout(() => {
          if (finished) return;
          finished = true;
          if (get().active?.requestId === requestId) set({ active: null });
          if (get().conversationId === conversationId) void load(conversationId).catch(() => {});
        }, 1000);
      })
      .catch((e) => {
        finished = true;
        if (frame) cancelAnimationFrame(frame);
        if (get().active?.requestId === requestId) set({ active: null });
        if (!started) {
          // 什么都没写进数据库：撤掉占位消息
          if (get().conversationId === conversationId) {
            set((s) => ({ messages: s.messages.filter((m) => m.id !== userTmp && m.id !== assistantTmp) }));
          }
          rejectStart(e);
          return;
        }
        const kind = isAppError(e) && e.kind === "invalid_input" ? "invalid_input" : "internal";
        update(conversationId, assistantId, (m) => ({ ...m, status: "error", error: { kind, message: errorMessage(e) } }));
      });
    return startPromise;
  }

  return {
    conversationId: null,
    messages: [],
    loading: false,
    loadError: null,
    active: null,
    open: async (id) => {
      if (id === get().conversationId && !get().loadError) return;
      set({ conversationId: id, messages: [], loadError: null, loading: id !== null });
      if (!id) return;
      const conv = useConversations.getState().items.find((c) => c.id === id);
      const models = useModels.getState();
      if (conv?.model_id && models.ids.includes(conv.model_id)) models.select(conv.model_id);
      try {
        await load(id);
      } catch (e) {
        if (get().conversationId === id) set({ loading: false, loadError: errorMessage(e) });
      }
    },
    send: async (text, model) => {
      if (get().active) throw new Error("正在生成回答，请稍候");
      let conversationId = get().conversationId;
      if (!conversationId) {
        const conv = await ipc.convCreate(model);
        useConversations.getState().upsert(conv);
        conversationId = conv.id;
        set({ conversationId, messages: [], loading: false, loadError: null });
      }
      const user = placeholder("user", text);
      const assistant = placeholder("assistant", "", model);
      set((s) => ({ messages: [...s.messages, user, assistant] }));
      await run(conversationId, model, text, user.id, assistant.id);
    },
    stop: () => {
      const a = get().active;
      if (a) void ipc.chatCancel(a.requestId);
    },
    regenerate: async (id, model) => {
      const conversationId = get().conversationId;
      if (get().active || !conversationId || id.startsWith("tmp-")) return;
      try {
        await ipc.msgDelete(id);
      } catch {
        await load(conversationId).catch(() => {});
        return;
      }
      const assistant = placeholder("assistant", "", model);
      set((s) => ({ messages: [...s.messages.filter((m) => m.id !== id), assistant] }));
      await run(conversationId, model, null, null, assistant.id).catch(() => load(conversationId).catch(() => {}));
    },
    reset: () => {
      get().stop();
      set({ conversationId: null, messages: [], loading: false, loadError: null, active: null });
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

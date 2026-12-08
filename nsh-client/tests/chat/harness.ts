import type { ActionReceipt, ChatEntry, ChatTarget, Conversation, EntryAction, EntryTarget, ReactionResult, SendReceipt, Upload } from "../../src/features/chat/contracts";
import { ChatSession, entryTarget } from "../../src/features/chat/session";

export function deferred<Value>(): { promise: Promise<Value>; resolve: (value: Value) => void; reject: (reason: unknown) => void } {
  let resolve!: (value: Value) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<Value>((accept, decline) => { resolve = accept; reject = decline; });
  return { promise, resolve, reject };
}

export const targetA: ChatTarget = { botId: "bot-a", epoch: 1 };
export const targetB: ChatTarget = { botId: "bot-b", epoch: 2 };
export const threadOne: ChatTarget = { botId: "bot-a", taskId: "task-1", threadId: "thread-1", epoch: 3 };
export const threadTwo: ChatTarget = { botId: "bot-a", taskId: "task-2", threadId: "thread-2", epoch: 4 };
export const upload: Upload = { id: "upload-a", name: "附件.txt", size: 3, type: "text/plain" };

export function message(id = "message-a", botId = "bot-a"): ChatEntry {
  return { id, botId, seq: id === "message-a" ? 1 : 2, rev: 1, kind: "agent", text: "答复", data: { final: true, author: botId, reactions: [] } };
}

export function permission(botId = "bot-a"): ChatEntry {
  return { id: "permission-a", botId, seq: 10, rev: 1, kind: "permission", text: "", data: { title: "执行命令", status: "pending", options: [{ optionId: "allow-id", kind: "allow_once", name: "真实选项" }, { optionId: "deny-id", kind: "reject_once", name: "拒绝" }] } };
}

export function decision(botId = "bot-a"): ChatEntry {
  return { id: "decision-a", botId, seq: 11, rev: 1, kind: "notice", text: "选择分支", data: { decision: true, status: "pending", choices: ["继续", "停止"], ownWords: true } };
}

export function sendReceipt(target: ChatTarget, outcome: SendReceipt["outcome"] = "sent", id = "send-1"): SendReceipt {
  return { id, target: { ...target }, outcome, nonce: `nonce-${id}`, message: "测试回执" };
}

export function actionReceipt(target: ChatTarget, entry?: EntryTarget, outcome: ActionReceipt["outcome"] = "succeeded"): ActionReceipt {
  return { id: "action-1", target: { ...target }, ...(entry ? { entry: { ...entry } } : {}), outcome, message: "测试回执" };
}

export function reactionResult(entry: ChatEntry, outcome: ReactionResult["outcome"] = "succeeded"): ReactionResult {
  return { id: "react-1", target: entryTarget(entry), outcome, message: "测试回执", observation: { target: entryTarget(entry), rev: 2, reactions: ["👍"], source: "canonical" } };
}

export function harness() {
  const state = {
    target: { ...targetA } as ChatTarget | null,
    messages: [message()] as ChatEntry[],
    online: true,
    activity: { working: false, canStop: false, talk: null as boolean | null, talkFiles: null as boolean | null, canQueueActions: true },
    sent: [] as { target: ChatTarget; text: string; files: readonly Upload[]; reply: unknown }[],
    reacted: [] as { target: ChatTarget; entry: EntryTarget; emoji: string }[],
    actions: [] as { target: ChatTarget; action: EntryAction }[],
    staged: 0,
    reads: [] as { target: ChatTarget; id: string }[],
  };
  const session = new ChatSession();
  const port: Conversation = {
    session,
    target: () => state.target,
    bot: () => state.target ? { id: state.target.botId, name: "同名 Bot", online: state.online } : null,
    bots: () => ["bot-a", "bot-b"].map(id => ({ id, name: "同名 Bot", online: state.online })),
    messages: () => state.messages,
    threads: () => [threadOne, threadTwo].map(target => ({ botId: target.botId, taskId: target.taskId!, threadId: target.threadId!, title: "同名工作", status: "working" })),
    history: () => ({ loading: false, loadingOlder: false, hasOlder: false, error: "" }),
    activity: () => state.activity,
    send: async (target, text, files, reply) => { state.sent.push({ target: { ...target }, text, files: [...files], reply }); return sendReceipt(target); },
    reviewSend: async (target, id) => { state.reads.push({ target: { ...target }, id }); return sendReceipt(target, "sent", id); },
    stop: async target => actionReceipt(target),
    refresh: async () => {},
    loadOlder: async () => {},
    selectThread: async (target, thread) => { state.target = thread ? { botId: thread.botId, taskId: thread.taskId, threadId: thread.threadId, epoch: target.epoch + 1 } : { botId: target.botId, epoch: target.epoch + 1 }; },
    action: async (target, action) => { state.actions.push({ target: { ...target }, action }); return actionReceipt(target, action.entry); },
    react: async (target, entry, emoji) => { state.reacted.push({ target: { ...target }, entry: { ...entry }, emoji }); return reactionResult(state.messages.find(row => row.id === entry.id)!); },
    readReactions: async (_target, entry) => ({ ...reactionResult(state.messages.find(row => row.id === entry.id)!), observation: { target: entry, source: "freshRead", rev: 2, reactions: ["👍"] } }),
    stageUpload: async (_target, file) => { state.staged += 1; return { id: `upload-${state.staged}`, name: file.name, type: file.type, size: file.size }; },
    sharedFiles: () => [],
    readAttachment: async (_target, entry, file) => ({ target: entry, fileId: file.id, verified: true, kind: "text", text: "已校验内容" }),
  };
  return { session, port, state };
}

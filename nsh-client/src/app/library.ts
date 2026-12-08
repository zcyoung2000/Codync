import { cleanup, Storage } from "nsh";
import type { Conversation, ChatTarget, SendReceipt } from "../features/chat/contracts";
import { laneKey } from "../features/chat/session";
import { bindLibrarySend, mutationChanged } from "../features/library/ports";
import { string, type FeatureClient, type MutationResult } from "../features/contracts";

export type LibraryDraftStorage = Pick<typeof Storage, "getItem" | "setItem">;
const DRAFT_BYTES = 2 * 1024 * 1024;

function serializeDrafts(drafts: Map<string, string>): string {
  const value = JSON.stringify([...drafts]);
  if (drafts.size > 128 || new TextEncoder().encode(value).length > DRAFT_BYTES) throw new Error("产物草稿超过本机保存预算。");
  return value;
}

function restoreDrafts(value: string | null): Map<string, string> {
  const restored = new Map<string, string>();
  if (value === null) return restored;
  if (new TextEncoder().encode(value).length > DRAFT_BYTES) throw new Error("产物草稿超过本机读取预算。");
  const rows: unknown = JSON.parse(value);
  if (!Array.isArray(rows) || rows.length > 128) throw new Error("产物草稿格式无效。");
  for (const row of rows) {
    if (!Array.isArray(row) || row.length !== 2 || typeof row[0] !== "string" || !row[0].length || row[0].length > 1024
      || typeof row[1] !== "string" || row[1].length > 32 * 1024 || restored.has(row[0])) throw new Error("产物草稿记录无效或身份重复。");
    restored.set(row[0], row[1]);
  }
  return restored;
}

export function installLibraryComposer(client: FeatureClient, conversation: Conversation, storage: LibraryDraftStorage = Storage): () => void {
  const drafts = new Map<string, string>();
  const requests = new Map<string, ChatTarget>();
  let alive = true;
  let restored = false;
  let writing = false;
  let pending = false;
  let revision = 0;
  const save = () => {
    pending = true;
    if (!alive || !restored || writing) return;
    writing = true;
    void (async () => {
      try {
        while (alive && pending) {
          const value = serializeDrafts(drafts);
          const captured = revision;
          pending = false;
          await storage.setItem("codync.library-drafts.v1", value);
          if (alive && captured === revision && !pending) conversation.acknowledgeSavedDrafts?.("library");
        }
      } catch {
        pending = true;
        if (alive) client.notify("产物草稿保存结果未确认；输入保留在本窗口，没有自动重试，请保留窗口。");
      }
      finally { writing = false; }
    })();
  };
  void (async () => {
    const value = await storage.getItem("codync.library-drafts.v1");
    if (!alive) return;
    const original = restoreDrafts(value);
    for (const [key, text] of drafts) original.set(key, text);
    serializeDrafts(original);
    drafts.clear();
    for (const [key, text] of original) drafts.set(key, text);
    restored = true;
    mutationChanged(client);
    if (pending) save();
  })().catch(() => {
    if (alive) client.notify("本机产物草稿无法完整读取，已暂停写入以保留原记录；当前输入仅保留在本窗口。请保留窗口并在解决存储问题后重新打开应用。");
  });
  const receipt = (result: SendReceipt, id = result.id): MutationResult => ({ id, outcome: result.outcome === "sent" ? "succeeded" : result.outcome === "rejected" ? "failed" : result.outcome, message: result.message });
  const stop = bindLibrarySend(client, {
    recorded: () => { revision++; save(); },
    draft: key => drafts.get(key) ?? "",
    setDraft(key, text) {
      if (!alive) throw new Error("产物草稿会话已关闭。");
      if (!key.length || key.length > 1024 || text.length > 32 * 1024 || drafts.size >= 128 && !drafts.has(key)) throw new Error("产物草稿超过本机保存预算，原草稿保留。");
      revision++; drafts.set(key, text); save();
    },
    async send(input) {
      const target = conversation.target();
      if (!target || target.threadId || target.botId !== input.botId || !client.online()) return { id: "", outcome: "notSent", message: "当前聊天目标已变化，本次未提交。" };
      const entry = conversation.messages().find(row => row.id === input.entryId && row.botId === input.botId && row.kind === "agent" && row.data.final === true && row.data.removed !== true);
      if (!entry) return { id: "", outcome: "notSent", message: "产物所属消息尚未载入聊天；请先载入原消息，本次未提交。" };
      const result = await conversation.send({ ...target }, input.text, [], { id: entry.id, author: string(entry.data.author, entry.botId), text: entry.text.slice(0, 500), artifact: input.artifactId });
      if (result.id && result.outcome === "unknown") requests.set(result.id, { ...target });
      return receipt(result);
    },
    async reconcile(id) {
      const original = requests.get(id);
      if (!original || !conversation.target() || laneKey(conversation.target()!) !== laneKey(original)) return { id, outcome: "unknown", message: "原发送目标未载入；未发起新请求。" };
      const result = await conversation.reviewSend(original, id);
      if (result.outcome !== "unknown") requests.delete(id);
      return receipt(result, id);
    },
  });
  const close = () => { alive = false; stop(); };
  cleanup(close);
  return close;
}

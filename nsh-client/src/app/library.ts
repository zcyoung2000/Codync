import { cleanup, Storage } from "nsh";
import type { Conversation, ChatTarget, SendReceipt } from "../features/chat/contracts";
import { laneKey } from "../features/chat/session";
import { bindLibrarySend } from "../features/library/ports";
import { string, type FeatureClient, type MutationResult } from "../features/contracts";

export function installLibraryComposer(client: FeatureClient, conversation: Conversation): void {
  const drafts = new Map<string, string>();
  const changed = new Set<string>();
  const requests = new Map<string, ChatTarget>();
  let alive = true;
  let writing = false;
  let desired = "";
  const save = () => {
    desired = JSON.stringify([...drafts]);
    if (writing || new TextEncoder().encode(desired).length > 2 * 1024 * 1024) return;
    writing = true;
    void (async () => {
      try { while (desired) { const value = desired; desired = ""; await Storage.setItem("codync.library-drafts.v1", value); if (alive && value === JSON.stringify([...drafts])) conversation.acknowledgeSavedDrafts?.("library"); } }
      catch { desired = ""; if (alive) client.notify("产物草稿尚未保存到本机。"); }
      finally { writing = false; }
    })();
  };
  void Storage.getItem("codync.library-drafts.v1").then(value => {
    if (!alive || !value || value.length > 2 * 1024 * 1024) return;
    const rows: unknown = JSON.parse(value);
    if (!Array.isArray(rows) || rows.length > 128) return;
    for (const row of rows) if (Array.isArray(row) && row.length === 2 && typeof row[0] === "string" && row[0].length <= 1024 && typeof row[1] === "string" && row[1].length <= 32 * 1024 && !changed.has(row[0])) drafts.set(row[0], row[1]);
  }).catch(() => { if (alive) client.notify("本机产物草稿无法读取。"); });
  const receipt = (result: SendReceipt, id = result.id): MutationResult => ({ id, outcome: result.outcome === "sent" ? "succeeded" : result.outcome === "rejected" ? "failed" : result.outcome, message: result.message });
  const stop = bindLibrarySend(client, {
    recorded: () => save(),
    draft: key => drafts.get(key) ?? "",
    setDraft(key, text) {
      if (text.length > 32 * 1024 || drafts.size >= 128 && !drafts.has(key)) { client.notify("产物草稿超过本机保存预算，原草稿保留。"); return; }
      changed.add(key); drafts.set(key, text); save();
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
  cleanup(() => { alive = false; stop(); });
}

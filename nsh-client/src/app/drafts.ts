import { cleanup, Storage } from "nsh";
import type { ChatSession } from "../features/chat/session";

export type DraftStorage = Pick<typeof Storage, "getItem" | "setItem">;

export function persistDrafts(session: ChatSession, notify: (message: string) => void, saved?: () => void, storage: DraftStorage = Storage): void {
  let alive = true;
  let restored = false;
  let queued = false;
  let writing = false;
  let desired = "";
  let latest = "";
  const save = () => {
    if (!alive || !restored || queued) return;
    queued = true;
    queueMicrotask(() => {
      queued = false;
      if (!alive) return;
      const value = JSON.stringify(session.savedDrafts());
      if (value === latest) { if (!writing) saved?.(); return; }
      if (new TextEncoder().encode(value).length > 2 * 1024 * 1024) { notify("聊天草稿超过本机保存预算；仍保留在当前窗口。"); return; }
      latest = value;
      desired = value;
      if (writing) return;
      writing = true;
      void (async () => {
        try {
          while (desired) { const pending = desired; desired = ""; await storage.setItem("codync.chat-drafts.v1", pending); if (alive && pending === JSON.stringify(session.savedDrafts())) saved?.(); }
        } catch { latest = ""; desired = ""; if (alive) notify("聊天草稿尚未保存到本机；请保留当前窗口。"); }
        finally { writing = false; }
      })();
    });
  };
  const stop = session.subscribe(save);
  void storage.getItem("codync.chat-drafts.v1").then(value => {
    if (!alive) return;
    if (value !== null) {
      if (new TextEncoder().encode(value).length > 2 * 1024 * 1024) throw new Error("草稿数据超过本机读取预算。");
      session.restoreDrafts(JSON.parse(value));
    }
    restored = true;
    save();
  }).catch(() => { if (alive) notify("本机历史草稿无法读取，已暂停写入以保留原内容；当前输入仅保留在本窗口。请保留窗口并在解决存储问题后重新打开应用。"); });
  cleanup(() => { alive = false; stop(); });
}

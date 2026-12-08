import { signal } from "nsh";
import type { AppStore } from "./store";
import { mutationScope } from "./protocol";
import { object, string, type JsonObject } from "../features/contracts";

type VisibilityStore = Pick<AppStore, "bots" | "state" | "snapshot" | "online" | "tick" | "selectionAction" | "threadOpenState" | "mutationReceipts" | "command" | "wait" | "feature" | "notify" | "page">;

export function rosterIncomplete(snapshot: JsonObject): boolean {
  const truncated = object(snapshot.truncated);
  return truncated.bots === true || truncated.budget === true || !Array.isArray(snapshot.bots)
    || snapshot.bots.some(row => object(row).truncated === true);
}

export function visibilityEligible(row: JsonObject | undefined, hidden: boolean): boolean {
  if (!row || !string(row.id) || row.truncated === true || !row.config || typeof row.config !== "object" || Array.isArray(row.config)) return false;
  const config = object(row.config);
  if (config.deleted === true || config.plain === true) return false;
  return hidden ? row.lead === false && config.hidden !== true : config.hidden === true;
}

export function hiddenBots(rows: JsonObject[]): JsonObject[] {
  return rows.filter(row => object(row.config).hidden === true && object(row.config).plain !== true)
    .sort((left, right) => string(left.name).localeCompare(string(right.name)));
}

export function createBotVisibility(store: VisibilityStore) {
  const pending = signal<string | null>(null);
  let alive = true;
  const row = (id: string) => store.bots().find(bot => bot.id === id);
  const unresolved = (id: string) => store.mutationReceipts().some(receipt => receipt.scope === mutationScope("updateBot", { id }) && receipt.outcome === "unknown");
  const available = (id: string, hidden: boolean) => alive && store.online() && !store.selectionAction() && !store.threadOpenState()?.pending
    && !rosterIncomplete(store.snapshot()) && !unresolved(id) && visibilityEligible(row(id), hidden);
  const change = async (id: string, hidden: boolean, confirm?: (name: string) => Promise<boolean>) => {
    if (pending()) return;
    store.tick();
    if (!available(id, hidden)) { store.notify("Bot 身份、列表完整性或操作状态未确认；本次未提交。"); return; }
    const sessionId = string(store.state().sessionId);
    let generation = string(store.state().generation);
    const page = store.page();
    const sameContext = () => alive && store.state().sessionId === sessionId && store.state().generation === generation && store.page() === page;
    pending.set(id);
    try {
      if (hidden && (!confirm || !await confirm(string(row(id)?.name, id)))) return;
      store.tick();
      if (!sameContext() || !available(id, hidden)) throw new Error("确认期间目标或状态已变化；本次未提交。");
      if (store.snapshot().selectedBot !== id) {
        const receipt = await store.command("select", { botId: id });
        generation = string(receipt.generation);
        const ready = await store.wait(current => current.sessionId !== sessionId || current.generation !== generation
          || current.closed === true || object(current.snapshot).online !== true || current.selecting === false ? current : null);
        if (ready.sessionId !== sessionId || ready.generation !== generation || ready.selecting !== false
          || object(ready.snapshot).selectedBot !== id || object(ready.snapshot).selectedThread != null) throw new Error("未确认原 Bot 已载入；本次未提交。");
      }
      store.tick();
      if (!sameContext() || !available(id, hidden) || store.snapshot().selectedBot !== id) throw new Error("原 Bot 的最新完整状态不可用；本次未提交。");
      const result = await store.feature.mutate("updateBot", { id, hidden }, hidden ? "隐藏 Bot" : "恢复 Bot");
      store.notify(result.message);
    } catch (error) {
      store.notify(`未完成 Bot 显示设置；没有自动重试。${String(error)}`);
    } finally { pending.set(null); }
  };
  return { pending: () => pending(), canChange: (id: string, hidden: boolean) => pending() === null && available(id, hidden), change, close: () => { alive = false; } };
}

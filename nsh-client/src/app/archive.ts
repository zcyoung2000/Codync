import { cleanup, computed, effect, signal, untracked } from "nsh";
import { array, object, string, type JsonObject } from "../features/contracts";
import type { AppStore } from "./store";

export function parseArchive(value: unknown, before?: number): { rows: JsonObject[]; more: boolean } {
  const page = object(value);
  if (!Array.isArray(page.threads) || page.threads.length > 500 || typeof page.more !== "boolean") throw new Error("历史线程分页格式无效。");
  const identities = new Set<string>();
  const rows = array(page.threads).map(object);
  for (const row of rows) {
    const key = `${string(row.botId)}/${string(row.id)}`;
    if (!string(row.botId) || !string(row.id) || !string(row.thread) || typeof row.title !== "string"
      || !Number.isSafeInteger(row.endedAt) || Number(row.endedAt) < 0 || before !== undefined && Number(row.endedAt) >= before || identities.has(key)) throw new Error("历史线程归属、结束时间或分页游标无效。");
    identities.add(key);
  }
  return { rows, more: page.more };
}

export function createArchive(store: Pick<AppStore, "state" | "generation" | "online" | "feature">, enabled: () => boolean) {
  const rows = signal<JsonObject[]>([]);
  const loading = signal(false);
  const more = signal(true);
  const error = signal("");
  let request = 0;
  let alive = true;
  const identity = computed(() => JSON.stringify([store.state().sessionId, store.generation(), store.online()]));
  const load = async () => {
    if (!alive || !enabled() || !store.online() || loading() || !more()) return;
    const token = ++request;
    const captured = identity();
    const before = rows().length ? Math.min(...rows().map(row => Number(row.endedAt))) : undefined;
    loading.set(true); error.set("");
    try {
      const page = parseArchive(await store.feature.read("olderThreads", before === undefined ? {} : { before }), before);
      if (!alive || token !== request || identity() !== captured) return;
      const seen = new Set(rows().map(row => `${string(row.botId)}/${string(row.id)}`));
      const added = page.rows.filter(row => !seen.has(`${string(row.botId)}/${string(row.id)}`));
      if (rows().length + added.length > 5000) throw new Error("已达到 5,000 条历史线程的当前窗口预算；可缩小范围后查看。");
      rows.update(current => [...current, ...added]);
      more.set(page.more && added.length > 0);
    } catch (reason) {
      if (alive && token === request) { error.set(String(reason)); more.set(false); }
    } finally { if (alive && token === request) loading.set(false); }
  };
  const refresh = () => { request++; rows.set([]); loading.set(false); more.set(true); error.set(""); void load(); };
  effect(() => {
    const active = enabled(); identity();
    untracked(() => { request++; rows.set([]); loading.set(false); more.set(true); error.set(""); if (active) void load(); });
  });
  cleanup(() => { alive = false; request++; });
  return { rows: () => rows(), loading: () => loading(), more: () => more(), error: () => error(), load, refresh };
}

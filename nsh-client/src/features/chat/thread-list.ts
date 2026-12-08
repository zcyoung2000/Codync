import { array, number, object, string, type JsonObject } from "../contracts";

export type ThreadFilter = "all" | "active" | "needsYou" | "ended";
export type ThreadGrouping = "bot" | "none";
export type ThreadOrder = "status" | "created";
export type ThreadRow = { key: string; task: JsonObject; owner: JsonObject };
export type ThreadSection = { key: string; title: string; rows: ThreadRow[] };

const activeStatuses = new Set(["working", "waiting", "needsYou"]);
const endedStatuses = new Set(["done", "failed", "stopped"]);
const words: Record<string, string> = { waiting: "等待中", working: "进行中", needsYou: "需要你处理", done: "已完成", failed: "失败", stopped: "已停止" };

export function threadStatus(task: JsonObject): string {
  const status = string(task.status);
  return Object.prototype.hasOwnProperty.call(words, status) ? words[status] : "状态未知";
}

export function collectThreads(bots: JsonObject[], older: JsonObject[]): ThreadRow[] {
  const owners = new Map(bots.filter(bot => string(bot.id)).map(bot => [string(bot.id), bot]));
  const rows = new Map<string, ThreadRow>();
  const add = (owner: JsonObject, task: JsonObject) => {
    if (!string(task.id)) return;
    const key = JSON.stringify([owner.id, task.id]);
    if (!rows.has(key)) rows.set(key, { key, task, owner });
  };
  for (const owner of owners.values()) for (const task of array(object(owner.config).work)) add(owner, object(task));
  for (const task of older) {
    const owner = owners.get(string(task.botId));
    if (owner) add(owner, task);
  }
  return [...rows.values()];
}

export function threadSections(rows: ThreadRow[], options: { query: string; filter: ThreadFilter; grouping: ThreadGrouping; order: ThreadOrder }): ThreadSection[] {
  const query = options.query.trim().toLocaleLowerCase();
  const rank = (task: JsonObject) => task.status === "needsYou" ? 0 : task.status === "working" ? 1 : task.status === "waiting" ? 2 : 3;
  const visible = rows.map((row, sourceOrder) => ({ row, sourceOrder })).filter(({ row: { task, owner } }) => {
    const status = string(task.status);
    return (options.filter === "all" || options.filter === "active" && activeStatuses.has(status)
      || options.filter === "needsYou" && status === "needsYou" || options.filter === "ended" && endedStatuses.has(status))
      && `${string(task.title)} ${string(owner.name)}`.toLocaleLowerCase().includes(query);
  }).sort((left, right) => (options.order === "status" ? rank(left.row.task) - rank(right.row.task) : 0)
    || number(right.row.task.createdAt) - number(left.row.task.createdAt) || left.sourceOrder - right.sourceOrder)
    .map(({ row }) => row);
  const groups = new Map<string, ThreadSection>();
  for (const row of visible) {
    const urgent = row.task.status === "needsYou";
    const key = urgent ? "needsYou" : options.grouping === "bot" ? `bot:${string(row.owner.id)}` : "recent";
    const title = urgent ? "需要你处理" : options.grouping === "bot" ? string(row.owner.name, "未命名 Bot") : "全部工作";
    if (!groups.has(key)) groups.set(key, { key, title, rows: [] });
    groups.get(key)!.rows.push(row);
  }
  const keys = options.grouping === "bot" ? ["needsYou", ...new Set(rows.map(row => `bot:${string(row.owner.id)}`))] : ["needsYou", "recent"];
  return keys.flatMap(key => groups.has(key) ? [groups.get(key)!] : []);
}

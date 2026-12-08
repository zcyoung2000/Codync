import { array, number, object, string, type JsonObject } from "../contracts";

export type ThreadFilter = "all" | "active" | "needsYou" | "ended";
export type ThreadGrouping = "folder" | "bot" | "computer" | "none";
export type ThreadOrder = "status" | "created";
export type ThreadRow = { key: string; task: JsonObject; owner: JsonObject };
export type ThreadSection = { key: string; title: string; rows: ThreadRow[] };
export type ThreadMetadata = {
  folder: string | null;
  ownFolder: boolean;
  worktree: { branch: string; path: string } | null;
  source: { kind: "routine" | "request"; id: string | null } | null;
  createdAt: number;
  startedAt: number | null;
  endedAt: number | null;
  cwd: string | null;
  plain: boolean;
  complete: boolean;
};

const activeStatuses = new Set(["working", "waiting", "needsYou"]);
const endedStatuses = new Set(["done", "failed", "stopped"]);
const words: Record<string, string> = { waiting: "等待中", working: "进行中", needsYou: "需要你处理", done: "已完成", failed: "失败", stopped: "已停止" };

export function threadStatus(task: JsonObject): string {
  const status = string(task.status);
  return Object.prototype.hasOwnProperty.call(words, status) ? words[status] : "状态未知";
}

export function threadMetadata({ task, owner }: ThreadRow): ThreadMetadata {
  const config = object(owner.config);
  const complete = task.truncated !== true && owner.truncated !== true && config.truncated !== true;
  const worktree = object(task.worktree);
  const source = object(task.source);
  const timestamp = (value: unknown) => typeof value === "number" && Number.isSafeInteger(value) ? value : null;
  return {
    folder: complete ? string(task.folder) || null : null,
    ownFolder: complete && task.ownFolder === true,
    worktree: complete && typeof worktree.branch === "string" && typeof worktree.path === "string"
      ? { branch: worktree.branch, path: worktree.path } : null,
    source: complete && (source.kind === "routine" || source.kind === "request")
      ? { kind: source.kind, id: typeof source.id === "string" ? source.id : null } : null,
    createdAt: number(task.createdAt), startedAt: timestamp(task.startedAt), endedAt: timestamp(task.endedAt),
    cwd: complete && config.managedWorkspace !== true ? string(config.cwd) || null : null,
    plain: complete && config.plain === true,
    complete,
  };
}

export function threadsPartial(bots: JsonObject[], older: JsonObject[], truncated: unknown): boolean {
  const limits = object(truncated);
  return limits.bots === true || limits.budget === true || bots.some(owner => owner.truncated === true
    || object(owner.config).truncated === true || object(owner.config).workTruncated === true
    || array(object(owner.config).work).some(task => object(task).truncated === true))
    || older.some(task => task.truncated === true);
}

export function collectThreads(bots: JsonObject[], older: JsonObject[]): ThreadRow[] {
  const owners = new Map(bots.filter(bot => string(bot.id)).map(bot => [string(bot.id), bot]));
  const rows = new Map<string, ThreadRow>();
  const add = (owner: JsonObject, task: JsonObject) => {
    if (!string(task.id)) return;
    const key = JSON.stringify([owner.id, task.id]);
    if (!rows.has(key)) rows.set(key, { key, task, owner });
  };
  const archived = new Map<string, JsonObject[]>();
  for (const task of older) {
    const ownerId = string(task.botId);
    if (!archived.has(ownerId)) archived.set(ownerId, []);
    archived.get(ownerId)!.push(task);
  }
  for (const owner of owners.values()) {
    for (const task of array(object(owner.config).work)) add(owner, object(task));
    for (const task of archived.get(string(owner.id)) ?? []) add(owner, task);
  }
  return [...rows.values()];
}

export function threadSections(rows: ThreadRow[], options: { query: string; filter: ThreadFilter; grouping: ThreadGrouping; order: ThreadOrder; active?: boolean; computerOf?: (owner: JsonObject) => string | null }): ThreadSection[] {
  const query = options.query.trim().toLocaleLowerCase();
  const rank = (task: JsonObject) => task.status === "needsYou" ? 0 : task.status === "working" ? 1 : task.status === "waiting" ? 2 : 3;
  const time = (metadata: ThreadMetadata) => options.active ? metadata.endedAt ?? metadata.startedAt ?? metadata.createdAt : metadata.createdAt;
  const botKey = (row: ThreadRow) => threadMetadata(row).plain ? "bot:plain" : `bot:${string(row.owner.id)}`;
  const computerKey = (owner: JsonObject) => {
    const name = options.computerOf?.(owner);
    return name ? `computer:${name}` : "recent";
  };
  const visible = rows.map((row, sourceOrder) => ({ row, metadata: threadMetadata(row), sourceOrder })).filter(({ row: { task, owner } }) => {
    const status = string(task.status);
    return (options.filter === "all" || options.filter === "active" && activeStatuses.has(status)
      || options.filter === "needsYou" && status === "needsYou" || options.filter === "ended" && endedStatuses.has(status))
      && `${string(task.title)} ${string(owner.name)}`.toLocaleLowerCase().includes(query);
  }).sort((left, right) => (options.order === "status" ? rank(left.row.task) - rank(right.row.task) : 0)
    || time(right.metadata) - time(left.metadata) || left.sourceOrder - right.sourceOrder);
  const groups = new Map<string, ThreadSection>();
  for (const { row, metadata } of visible) {
    const urgent = row.task.status === "needsYou";
    let key = "recent";
    let title = options.grouping === "none" ? "全部工作" : "最近工作";
    if (urgent) { key = "needsYou"; title = "需要你处理"; }
    else if (options.grouping === "bot") {
      key = botKey(row); title = metadata.plain ? "无 Bot" : string(row.owner.name, "未命名 Bot");
    } else if (options.grouping === "computer") {
      key = computerKey(row.owner);
      if (key !== "recent") title = options.computerOf?.(row.owner) ?? title;
    } else if (options.grouping === "folder" && metadata.complete) {
      if (metadata.source?.kind === "routine") {
        key = `routine:${string(row.owner.id)}:${metadata.source.id ?? string(row.task.title)}`;
        title = string(row.task.title);
      } else if (metadata.ownFolder) { key = "folder:own"; title = "独立文件夹"; }
      else if (metadata.folder && !metadata.worktree && metadata.folder !== metadata.cwd) {
        key = `folder:${metadata.folder}`;
        title = metadata.folder.split(/[\\/]/).filter(Boolean).pop() ?? metadata.folder;
      }
    }
    if (!groups.has(key)) groups.set(key, { key, title, rows: [] });
    groups.get(key)!.rows.push(row);
  }
  const ordered = options.grouping === "bot" ? rows.map(botKey)
    : options.grouping === "computer" ? rows.map(row => computerKey(row.owner)) : [...groups.keys()];
  const keys = ["needsYou", ...new Set(ordered.filter(key => key !== "needsYou" && key !== "recent")), "recent"];
  return keys.flatMap(key => groups.has(key) ? [groups.get(key)!] : []);
}

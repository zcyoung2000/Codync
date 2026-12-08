import { array, object, string, type Json, type JsonObject } from "../features/contracts";
import type { ChatEntry, ChatTarget } from "../features/chat/contracts";

export const THREAD_HISTORY_PAGE_SIZE = 100;
const MAX_TRACKED_THREADS = 64;

export interface ThreadHistoryCursor {
  botId: string;
  taskId: string;
  threadId: string;
  historyGeneration: string;
  beforeSeq: string;
}

export interface ThreadHistoryStatus {
  loading: boolean;
  hasOlder: boolean;
  error: string;
}

interface PageState {
  target: ChatTarget;
  historyGeneration: string;
  cursor: ThreadHistoryCursor | null | undefined;
  entries: ChatEntry[];
  loading: boolean;
  error: string;
  request: number;
}

interface ParsedPage {
  entries: ChatEntry[];
  nextCursor: ThreadHistoryCursor | null;
  exhausted: boolean;
}

type ReadThreadHistory = (method: string, body: JsonObject) => Promise<Json>;
type IsCurrent = () => boolean;

function validDecimal(value: unknown, positive = false): value is string {
  return typeof value === "string" && value.length > 0 && value.length <= 20 && /^[0-9]+$/.test(value)
    && (!positive || /[1-9]/.test(value));
}

function compareDecimal(left: string, right: string): number {
  const normalizedLeft = left.replace(/^0+(?=\d)/, "");
  const normalizedRight = right.replace(/^0+(?=\d)/, "");
  return normalizedLeft.length - normalizedRight.length || normalizedLeft.localeCompare(normalizedRight);
}

function stateKey(target: ChatTarget): string {
  return JSON.stringify([target.botId, target.taskId ?? null, target.threadId ?? null]);
}

function cursorFor(target: ChatTarget, historyGeneration: string, beforeSeq: number): ThreadHistoryCursor {
  return { botId: target.botId, taskId: target.taskId!, threadId: target.threadId!, historyGeneration, beforeSeq: String(beforeSeq) };
}

function parseEntry(value: unknown, target: ChatTarget, beforeSeq: string): ChatEntry | null {
  const row = object(value);
  const id = string(row.id);
  const botId = string(row.botId);
  const seq = row.seq;
  const kind = string(row.kind);
  if (!id || botId !== target.threadId || !Number.isSafeInteger(seq) || typeof seq !== "number" || seq <= 0
    || !kind || typeof row.text !== "string" || compareDecimal(String(seq), beforeSeq) >= 0) {
    throw new Error("线程历史页含有不匹配的消息身份或序号。");
  }
  if (row.truncated === true) return null;
  if (row.data !== null && (typeof row.data !== "object" || Array.isArray(row.data))) throw new Error("线程历史页的消息数据格式无效。");
  return {
    id,
    botId,
    seq,
    kind,
    text: row.text,
    data: { ...object(row.data), ...(object(row.data).status === undefined && row.status !== undefined ? { status: row.status } : {}) },
    ...(Number.isSafeInteger(row.rev) && typeof row.rev === "number" && row.rev >= 0 ? { rev: row.rev } : {}),
  };
}

function parseCursor(value: unknown, target: ChatTarget, historyGeneration: string, previous: string): ThreadHistoryCursor {
  const row = object(value);
  const cursor = {
    botId: string(row.botId),
    taskId: string(row.taskId),
    threadId: string(row.threadId),
    historyGeneration: string(row.historyGeneration),
    beforeSeq: string(row.beforeSeq),
  };
  if (cursor.botId !== target.botId || cursor.taskId !== target.taskId || cursor.threadId !== target.threadId
    || cursor.historyGeneration !== historyGeneration || !validDecimal(cursor.beforeSeq, true)
    || compareDecimal(cursor.beforeSeq, previous) >= 0) throw new Error("线程历史下一页游标无效或未前进。");
  return cursor;
}

function parsePage(value: unknown, target: ChatTarget, historyGeneration: string, cursor: ThreadHistoryCursor): ParsedPage {
  const row = object(value);
  const pageTarget = object(row.target);
  if (pageTarget.botId !== target.botId || pageTarget.taskId !== target.taskId || pageTarget.threadId !== target.threadId) {
    throw new Error("线程历史返回了其他会话的消息。");
  }
  const rawEntries = array(row.entries);
  if (!Array.isArray(row.entries) || rawEntries.length > THREAD_HISTORY_PAGE_SIZE) throw new Error("线程历史页超过读取预算。");
  const ids = new Set<string>();
  let previousSeq = 0;
  const entries: ChatEntry[] = [];
  for (const value of rawEntries) {
    const entry = parseEntry(value, target, cursor.beforeSeq);
    const row = object(value);
    const id = string(row.id);
    const seq = row.seq as number;
    if (seq <= previousSeq || ids.has(id)) throw new Error("线程历史页重复或乱序。");
    previousSeq = seq;
    ids.add(id);
    if (entry) entries.push(entry);
  }
  if (typeof row.exhausted !== "boolean") throw new Error("线程历史页缺少结束状态。");
  if (row.exhausted) {
    if (row.nextCursor !== null) throw new Error("已结束的线程历史页仍带有下一页游标。");
    return { entries, nextCursor: null, exhausted: true };
  }
  if (row.nextCursor === null || row.nextCursor === undefined) throw new Error("线程历史页缺少前进游标。");
  return { entries, nextCursor: parseCursor(row.nextCursor, target, historyGeneration, cursor.beforeSeq), exhausted: false };
}

export class ThreadHistoryPages {
  private states = new Map<string, PageState>();

  constructor(private readonly changed: () => void) {}

  private state(target: ChatTarget, historyGeneration: string): PageState {
    const key = stateKey(target);
    let state = this.states.get(key);
    if (state) {
      if (state.target.epoch !== target.epoch || state.historyGeneration !== historyGeneration) {
        state.request++;
        state.target = { ...target };
        state.loading = false;
        state.error = "";
        if (state.historyGeneration !== historyGeneration) state.cursor = undefined;
        state.historyGeneration = historyGeneration;
      }
      return state;
    }
    if (this.states.size >= MAX_TRACKED_THREADS) {
      const unused = [...this.states].find(([, candidate]) => !candidate.loading);
      if (!unused) throw new Error("已打开的线程历史过多；当前读取仍在进行。");
      this.states.delete(unused[0]);
    }
    state = { target: { ...target }, historyGeneration, cursor: undefined, entries: [], loading: false, error: "", request: 0 };
    this.states.set(key, state);
    return state;
  }

  private observe(state: PageState, live: readonly ChatEntry[]): void {
    if (state.cursor !== undefined || !state.target.threadId) return;
    const oldest = live.filter(entry => entry.botId === state.target.threadId && !entry.local && Number.isSafeInteger(entry.seq) && entry.seq > 0)
      .reduce<number | null>((minimum, entry) => minimum === null ? entry.seq : Math.min(minimum, entry.seq), null);
    if (oldest === null) return;
    state.cursor = cursorFor(state.target, state.historyGeneration, oldest);
  }

  status(target: ChatTarget, historyGeneration: string, live: readonly ChatEntry[]): ThreadHistoryStatus {
    const state = this.state(target, historyGeneration);
    this.observe(state, live);
    return { loading: state.loading, hasOlder: state.cursor !== null && state.cursor !== undefined, error: state.error };
  }

  messages(target: ChatTarget, historyGeneration: string, live: readonly ChatEntry[]): ChatEntry[] {
    const state = this.state(target, historyGeneration);
    this.observe(state, live);
    const merged = new Map<string, ChatEntry>();
    for (const entry of state.entries) merged.set(entry.id, entry);
    for (const entry of live) if (entry.botId === target.threadId) merged.set(entry.id, entry);
    const messages = [...merged.values()].sort((left, right) => left.seq - right.seq || left.id.localeCompare(right.id));
    state.entries = messages.filter(entry => !entry.local && !entry.id.startsWith("local-"));
    return messages;
  }

  async load(
    target: ChatTarget,
    historyGeneration: string,
    live: readonly ChatEntry[],
    read: ReadThreadHistory,
    isCurrent: IsCurrent,
  ): Promise<void> {
    const state = this.state(target, historyGeneration);
    this.observe(state, live);
    if (!validDecimal(historyGeneration) || !target.taskId || !target.threadId || !state.cursor || state.loading || !isCurrent()) return;
    const cursor = { ...state.cursor };
    const request = ++state.request;
    state.loading = true;
    state.error = "";
    this.changed();
    try {
      const page = await read("threadHistory", {
        botId: target.botId,
        taskId: target.taskId,
        threadId: target.threadId,
        cursor,
        limit: THREAD_HISTORY_PAGE_SIZE,
      });
      const parsed = parsePage(page, target, historyGeneration, cursor);
      if (!isCurrent() || request !== state.request) return;
      const merged = new Map(state.entries.map(entry => [entry.id, entry]));
      for (const entry of parsed.entries) merged.set(entry.id, entry);
      state.entries = [...merged.values()];
      state.cursor = parsed.nextCursor;
      state.error = "";
    } catch (error) {
      if (isCurrent() && request === state.request) {
        state.error = error instanceof Error ? error.message : String(error);
      }
      throw error;
    } finally {
      if (request === state.request) {
        state.loading = false;
        this.changed();
      }
    }
  }
}

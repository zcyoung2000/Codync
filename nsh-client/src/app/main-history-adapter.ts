import type { ChatEntry } from "../features/chat/contracts";
import { object, string, type Json, type JsonObject } from "../features/contracts";
import {
  MAIN_HISTORY_PAGE_SIZE, type MainHistoryContext, type MainHistoryJournal, type MainHistoryPage,
  type MainHistorySource, type MainHistoryUpdate, type MainHistoryWindow,
} from "./main-history";
import { sameValue } from "./protocol";

const MAX_SEQUENCE = "9223372036854775807";

function decimal(value: unknown): value is string {
  return typeof value === "string" && /^(0|[1-9][0-9]{0,19})$/.test(value) && compareDecimal(value, "18446744073709551615") <= 0;
}

function compareDecimal(left: string, right: string): number {
  if (left.length !== right.length) return left.length < right.length ? -1 : 1;
  return left === right ? 0 : left < right ? -1 : 1;
}

function sequence(value: unknown): value is string {
  return decimal(value) && compareDecimal(value, MAX_SEQUENCE) <= 0;
}

function entry(value: unknown, botId: string): ChatEntry | null {
  const row = object(value);
  const kind = string(row.kind);
  if (!string(row.id) || row.botId !== botId || typeof row.seq !== "number" || !Number.isSafeInteger(row.seq) || row.seq <= 0
    || !kind || typeof row.text !== "string" || row.truncated === true
    || row.data === null || typeof row.data !== "object" || Array.isArray(row.data)
    || row.rev !== undefined && row.rev !== null && (typeof row.rev !== "number" || !Number.isSafeInteger(row.rev) || row.rev < 0)) return null;
  return {
    id: string(row.id), botId, seq: row.seq, ...(typeof row.rev === "number" ? { rev: row.rev } : {}),
    text: row.text, kind, data: { ...object(row.data), ...(object(row.data).status === undefined && row.status !== undefined ? { status: row.status } : {}) },
  };
}

function parseWindow(value: unknown, botId: string): MainHistoryWindow | null {
  if (value === null) return null;
  const row = object(value);
  if (row.botId !== botId || !decimal(row.historyGeneration) || !decimal(row.windowId)
    || row.beforeSeq !== null && (!sequence(row.beforeSeq) || row.beforeSeq === "0")) return null;
  return { botId, historyGeneration: row.historyGeneration, windowId: row.windowId, beforeSeq: row.beforeSeq as string | null };
}

function parseJournal(value: unknown): MainHistoryJournal | null {
  const row = object(value);
  if (!decimal(row.through) || !decimal(row.droppedThrough) || typeof row.overflowed !== "boolean" || !Array.isArray(row.records)) return null;
  const records: MainHistoryUpdate[] = [];
  let previous = "";
  for (const item of row.records) {
    const record = object(item);
    if (!decimal(record.sequence) || record.sequence === "0" || compareDecimal(record.sequence, row.droppedThrough) <= 0
      || previous && compareDecimal(record.sequence, previous) <= 0) return null;
    previous = record.sequence;
    if (record.kind === "upsert") {
      const owner = string(record.botId);
      const parsed = entry(record.entry, owner);
      if (!owner || !parsed) return null;
      records.push({ sequence: record.sequence, botId: owner, kind: "upsert", entry: parsed });
    } else if (record.kind === "remove") {
      const owner = string(record.botId);
      if (!owner || !string(record.id) || typeof record.seq !== "number" || !Number.isSafeInteger(record.seq) || record.seq <= 0
        || record.rev !== null && (typeof record.rev !== "number" || !Number.isSafeInteger(record.rev) || record.rev < 0)) return null;
      records.push({ sequence: record.sequence, botId: owner, kind: "remove", id: string(record.id), seq: record.seq, rev: record.rev as number | null });
    } else if (record.kind === "invalidate" && (record.botId === null || typeof record.botId === "string")) {
      records.push({ sequence: record.sequence, botId: record.botId as string | null, kind: "invalidate" });
    } else return null;
  }
  if (records.length > 32 || previous && compareDecimal(previous, row.through) > 0) return null;
  return { through: row.through, droppedThrough: row.droppedThrough, overflowed: row.overflowed, records };
}

export function mainHistorySource(state: JsonObject, live: readonly ChatEntry[]): MainHistorySource {
  const snapshot = object(state.snapshot);
  const history = object(snapshot.history);
  const botId = string(snapshot.selectedBot);
  const window = parseWindow(history.window, botId);
  const context = {
    sessionId: string(state.sessionId), botId, generation: string(state.generation),
    historyGeneration: window?.historyGeneration ?? string(snapshot.historyGeneration),
    windowId: window?.windowId ?? "",
  };
  const journal = parseJournal(history.updates);
  let unavailableReason = "";
  let journalError = "";
  if (!context.sessionId || !context.botId || !decimal(context.generation) || !decimal(context.historyGeneration)
    || window && window.historyGeneration !== snapshot.historyGeneration) unavailableReason = "Runtime 历史身份不可用，未读取更早消息。";
  else if (history.window !== null && !window) unavailableReason = "Runtime 未提供与当前 Bot 匹配的可信主聊天窗口。";
  else if (!window) unavailableReason = "Runtime 尚无完整主聊天历史窗口；保留现有记录，不使用投影猜测游标。";
  else if (window.beforeSeq === null) unavailableReason = "当前窗口没有安全的旧页边界；保留已交付消息，暂不可继续翻页。";
  if (!journal) journalError = "Runtime 主聊天更新记录格式无效，等待可信窗口重基。";
  if (journal && compareDecimal(journal.droppedThrough, journal.through) > 0) journalError = "Runtime 主聊天更新水位不一致。";
  return {
    context, live, window, journal, journalError, online: state.closed !== true && snapshot.online === true,
    mainChat: snapshot.selectedThread == null,
    initialLoading: state.selecting === true || history.initialLoading === true, loading: history.loading === true,
    error: string(history.error), unavailableReason,
  };
}

export async function readMainHistoryPage(
  read: (method: string, body: JsonObject) => Promise<Json>,
  context: MainHistoryContext,
  beforeSeq: string,
): Promise<MainHistoryPage> {
  if (!sequence(beforeSeq) || beforeSeq === "0" || !decimal(context.historyGeneration) || !decimal(context.windowId)) throw new Error("主聊天历史请求没有可信游标或窗口身份。");
  const cursor = { botId: context.botId, historyGeneration: context.historyGeneration, beforeSeq };
  const value = object(await read("mainHistory", { botId: context.botId, cursor, limit: MAIN_HISTORY_PAGE_SIZE }));
  if (!sameValue(value.target, { botId: context.botId, historyGeneration: context.historyGeneration })
    || !decimal(value.windowId) || value.windowId !== context.windowId || !decimal(value.updatesThrough)
    || !Array.isArray(value.entries) || value.entries.length > MAIN_HISTORY_PAGE_SIZE || typeof value.exhausted !== "boolean"
    || !Array.isArray(value.removedIds) || value.removedIds.length > MAIN_HISTORY_PAGE_SIZE
    || value.removedIds.some(id => !string(id)) || new Set(value.removedIds).size !== value.removedIds.length) throw new Error("主聊天历史页的目标、窗口、水位或预算不匹配。");
  let previous = 0;
  const ids = new Set<string>();
  const entries: ChatEntry[] = [];
  for (const raw of value.entries) {
    const parsed = entry(raw, context.botId);
    if (!parsed || parsed.seq <= previous || compareDecimal(String(parsed.seq), beforeSeq) >= 0 || ids.has(parsed.id)) {
      throw new Error("主聊天历史页含无效、截断、重复或乱序消息。");
    }
    previous = parsed.seq;
    ids.add(parsed.id);
    entries.push(parsed);
  }
  if (value.removedIds.some(id => ids.has(id as string))) throw new Error("主聊天页同时包含消息与撤回身份。");
  if (value.exhausted) {
    if (value.nextCursor !== null) throw new Error("主聊天末页仍带有下一页游标。");
    return { entries, removedIds: value.removedIds as string[], beforeSeq: null, windowId: value.windowId, updatesThrough: value.updatesThrough };
  }
  const next = object(value.nextCursor);
  if (!sequence(next.beforeSeq) || next.beforeSeq === "0" || compareDecimal(next.beforeSeq, beforeSeq) >= 0
    || !sameValue(next, { botId: context.botId, historyGeneration: context.historyGeneration, beforeSeq: next.beforeSeq })
    || entries.some(item => compareDecimal(String(item.seq), string(next.beforeSeq)) < 0)) throw new Error("主聊天历史下一页游标未前进、跨过消息或身份不匹配。");
  return { entries, removedIds: value.removedIds as string[], beforeSeq: next.beforeSeq, windowId: value.windowId, updatesThrough: value.updatesThrough };
}

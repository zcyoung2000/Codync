import type { ChatEntry } from "../features/chat/contracts";
import { object, string, type Json, type JsonObject } from "../features/contracts";
import { MAIN_HISTORY_PAGE_SIZE, type MainHistoryContext, type MainHistoryPage, type MainHistorySource } from "./main-history";
import { sameValue } from "./protocol";

function decimal(value: unknown): value is string {
  return typeof value === "string" && /^(0|[1-9][0-9]{0,19})$/.test(value);
}

function before(left: string, right: string): boolean {
  return left.length < right.length || left.length === right.length && left < right;
}

export function mainHistorySource(state: JsonObject, live: readonly ChatEntry[]): MainHistorySource {
  const snapshot = object(state.snapshot);
  const history = object(snapshot.history);
  const context = { sessionId: string(state.sessionId), botId: string(snapshot.selectedBot), generation: string(state.generation), historyGeneration: string(snapshot.historyGeneration) };
  const truncated = object(snapshot.truncated);
  const clippedRow = [snapshot.messages, snapshot.traceMessages].some(rows => Array.isArray(rows) && rows.some(row => object(row).truncated === true));
  let unavailableReason = "";
  if (!context.sessionId || !context.botId || !decimal(context.generation) || !decimal(context.historyGeneration)) unavailableReason = "Runtime 历史身份不可用，未读取更早消息。";
  else if (truncated.messages === true || truncated.traceMessages === true || clippedRow) unavailableReason = "Runtime 历史窗口已截断，尚无与显示窗口匹配的可信分页游标；未跳过消息。";
  else if (!decimal(history.beforeSeq) || history.beforeSeq === "0") unavailableReason = "Runtime 尚未提供可信的主聊天历史游标。";
  const removed = Array.isArray(snapshot.traceMessages) ? snapshot.traceMessages.map(object).filter(row => row.botId === context.botId
    && string(row.id) && object(row.data).removed === true && typeof row.seq === "number" && Number.isSafeInteger(row.seq)
    && typeof row.rev === "number" && Number.isSafeInteger(row.rev) && row.rev >= 0).map(row => ({ id: string(row.id), botId: context.botId,
      seq: row.seq as number, rev: row.rev as number, kind: string(row.kind), text: "", data: object(row.data) })) : [];
  return { context, live: [...live, ...removed], beforeSeq: !unavailableReason && history.exhausted !== true ? string(history.beforeSeq) : null,
    online: snapshot.online === true, initialLoading: state.selecting === true || history.initialLoading === true,
    refetching: snapshot.selectedThread == null && history.initialLoading === true, loading: history.loading === true,
    error: string(history.error), unavailableReason };
}

export async function readMainHistoryPage(
  read: (method: string, body: JsonObject) => Promise<Json>,
  context: MainHistoryContext,
  beforeSeq: string,
): Promise<MainHistoryPage> {
  const cursor = { botId: context.botId, historyGeneration: context.historyGeneration, beforeSeq };
  const value = object(await read("mainHistory", { botId: context.botId, cursor, limit: MAIN_HISTORY_PAGE_SIZE }));
  if (!sameValue(value.target, { botId: context.botId, historyGeneration: context.historyGeneration })
    || !Array.isArray(value.entries) || value.entries.length > MAIN_HISTORY_PAGE_SIZE
    || typeof value.exhausted !== "boolean") throw new Error("主聊天历史页的目标、预算或结束状态不匹配。");
  let previous = 0;
  const ids = new Set<string>();
  const entries: ChatEntry[] = [];
  for (const entry of value.entries) {
    const row = object(entry);
    if (!string(row.id) || row.botId !== context.botId || typeof row.seq !== "number" || !Number.isSafeInteger(row.seq)
      || row.seq <= previous || !before(String(row.seq), beforeSeq) || ids.has(string(row.id))
      || !string(row.kind) || typeof row.text !== "string" || row.truncated === true
      || row.data === null || typeof row.data !== "object" || Array.isArray(row.data)
      || row.rev !== undefined && row.rev !== null && (typeof row.rev !== "number" || !Number.isSafeInteger(row.rev) || row.rev < 0)) throw new Error("主聊天历史页含无效、截断、重复或乱序消息。");
    previous = row.seq;
    ids.add(string(row.id));
    entries.push({ id: string(row.id), botId: context.botId, seq: row.seq, ...(typeof row.rev === "number" ? { rev: row.rev } : {}), kind: row.kind as string, text: row.text,
      data: { ...object(row.data), ...(object(row.data).status === undefined && row.status !== undefined ? { status: row.status } : {}) } });
  }
  if (value.exhausted) {
    if (value.nextCursor !== null) throw new Error("主聊天末页仍带有下一页游标。");
    return { entries, beforeSeq: null };
  }
  const next = object(value.nextCursor);
  if (!decimal(next.beforeSeq) || next.beforeSeq === "0" || !before(next.beforeSeq, beforeSeq)
    || !sameValue(next, { botId: context.botId, historyGeneration: context.historyGeneration, beforeSeq: next.beforeSeq })
    || entries.some(entry => before(String(entry.seq), string(next.beforeSeq)))) throw new Error("主聊天历史下一页游标未前进、跨过消息或身份不匹配。");
  return { entries, beforeSeq: next.beforeSeq };
}

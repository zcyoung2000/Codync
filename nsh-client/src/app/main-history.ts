import type { ChatEntry } from "../features/chat/contracts";

export const MAIN_HISTORY_PAGE_SIZE = 100;
const MAX_TRACKED_BOTS = 64;
const MAX_JOURNAL_RECORDS = 32;
const PAGE_READ_DEADLINE_MS = 20_000;

export interface MainHistoryContext {
  sessionId: string;
  botId: string;
  generation: string;
  historyGeneration: string;
  windowId: string;
}

export interface MainHistoryWindow {
  botId: string;
  historyGeneration: string;
  windowId: string;
  beforeSeq: string | null;
}

export type MainHistoryUpdate =
  | { sequence: string; botId: string; kind: "upsert"; entry: ChatEntry }
  | { sequence: string; botId: string; kind: "remove"; id: string; seq: number; rev: number | null }
  | { sequence: string; botId: string | null; kind: "invalidate" };

export interface MainHistoryJournal {
  through: string;
  droppedThrough: string;
  overflowed: boolean;
  records: readonly MainHistoryUpdate[];
}

export interface MainHistorySource {
  context: MainHistoryContext;
  live: readonly ChatEntry[];
  window: MainHistoryWindow | null;
  journal: MainHistoryJournal | null;
  journalError: string;
  mainChat: boolean;
  online: boolean;
  initialLoading: boolean;
  loading: boolean;
  error: string;
  unavailableReason: string;
}

export interface MainHistoryPage {
  entries: readonly ChatEntry[];
  removedIds: readonly string[];
  beforeSeq: string | null;
  windowId: string;
  updatesThrough: string;
}

interface Tombstone {
  seq: number | null;
  rev: number | null;
}

interface PageState {
  context: MainHistoryContext;
  windowId: string | null;
  entries: Map<string, ChatEntry>;
  tombstones: Map<string, Tombstone>;
  cursor: string | null | undefined;
  watermark: string | null;
  journal: Map<string, MainHistoryUpdate>;
  loading: boolean;
  error: string;
  request: number;
  stale: boolean;
  waiters: Set<() => void>;
}

class HistoryInvalidated extends Error {}

function compareDecimal(left: string, right: string): number {
  if (left.length !== right.length) return left.length < right.length ? -1 : 1;
  return left === right ? 0 : left < right ? -1 : 1;
}

function plusOne(value: string): string {
  const digits = value.split("").map(Number);
  for (let index = digits.length - 1; index >= 0; index--) {
    if (digits[index] < 9) {
      digits[index]++;
      return digits.join("");
    }
    digits[index] = 0;
  }
  return `1${digits.join("")}`;
}

function stateKey(context: MainHistoryContext): string {
  return JSON.stringify([context.sessionId, context.botId]);
}

function identityKey(context: MainHistoryContext): string {
  return JSON.stringify([context.sessionId, context.botId, context.generation, context.historyGeneration, context.windowId]);
}

function local(entry: ChatEntry): boolean {
  return entry.local === true || entry.id.startsWith("local-");
}

function copy(state: PageState): PageState {
  return { ...state, entries: new Map(state.entries), tombstones: new Map(state.tombstones), journal: new Map(state.journal) };
}

function usable(source: MainHistorySource): boolean {
  return source.mainChat && !source.initialLoading && !source.unavailableReason && !source.journalError && source.window !== null
    && source.window.beforeSeq !== null && source.journal !== null && source.window.botId === source.context.botId
    && source.window.historyGeneration === source.context.historyGeneration && source.window.windowId === source.context.windowId;
}

export class MainHistoryPages {
  private states = new Map<string, PageState>();

  constructor(private readonly changed: () => void) {}

  observe(source: MainHistorySource): void {
    for (const state of this.states.values()) {
      if (stateKey(state.context) === stateKey(source.context) && source.mainChat) continue;
      if (state.loading) this.cancel(state);
      if (state.context.sessionId !== source.context.sessionId || state.stale || state.watermark === null) continue;
      try { this.consume(state, source); }
      catch (error) { this.invalidate(state, error); }
    }
    if (source.mainChat && source.context.botId) this.state(source);
  }

  private cancel(state: PageState): void {
    state.request++;
    state.loading = false;
    this.wake(state);
  }

  private invalidate(state: PageState, error: unknown): void {
    state.stale = true;
    state.error = error instanceof Error ? error.message : String(error);
    this.cancel(state);
  }

  private state(source: MainHistorySource): PageState {
    const key = stateKey(source.context);
    let state = this.states.get(key);
    if (!state) {
      if (this.states.size >= MAX_TRACKED_BOTS) {
        const unused = [...this.states].find(([, candidate]) => !candidate.loading);
        if (!unused) throw new Error("已打开的 Bot 历史过多；当前读取仍在进行。");
        this.states.delete(unused[0]);
      }
      state = { context: { ...source.context }, windowId: null, entries: new Map(), tombstones: new Map(), cursor: undefined,
        watermark: null, journal: new Map(), loading: false, error: "", request: 0, stale: false, waiters: new Set() };
      this.states.set(key, state);
    }
    if (identityKey(state.context) !== identityKey(source.context)) {
      this.cancel(state);
      state.context = { ...source.context };
    }
    if ((!source.online || source.initialLoading || !source.mainChat) && state.loading) this.cancel(state);
    if (source.initialLoading || !source.mainChat) {
      if (source.mainChat && !state.stale && state.watermark !== null) {
        try { this.consume(state, source); }
        catch (error) { this.invalidate(state, error); }
      }
      return state;
    }

    if (!usable(source) && (state.windowId !== source.window?.windowId || source.journalError || state.stale)) {
      this.invalidate(state, source.journalError || source.unavailableReason || "主聊天窗口不可用；保留历史，等待重基。");
      return state;
    }

    if (usable(source) && (state.windowId !== source.window!.windowId || state.stale || state.watermark === null)) {
      this.seed(state, source);
      return state;
    }
    if (state.watermark !== null && !state.stale) {
      try {
        this.consume(state, source);
        const candidate = copy(state);
        for (const entry of source.live) this.upsert(candidate, entry, true, false);
        state.entries = candidate.entries;
        state.tombstones = candidate.tombstones;
      } catch (error) {
        this.invalidate(state, error);
        if (usable(source)) this.seed(state, source);
      }
    }
    if (!source.window || source.journalError) {
      this.invalidate(state, source.journalError || source.unavailableReason || "主聊天窗口不可用；保留历史，等待重基。");
    }
    return state;
  }

  private seed(state: PageState, source: MainHistorySource): void {
    if (!usable(source)) return;
    const window = source.window!;
    const newWindow = state.windowId !== window.windowId;
    const candidate: PageState = { ...state, windowId: window.windowId, entries: new Map(),
      tombstones: newWindow ? new Map() : new Map(state.tombstones), cursor: window.beforeSeq,
      watermark: source.journal!.through, journal: new Map(), stale: false, error: "" };
    try {
      for (const entry of source.live) {
        if (local(entry) || compareDecimal(String(entry.seq), window.beforeSeq!) < 0) continue;
        if (!newWindow && state.entries.has(entry.id)) candidate.entries.set(entry.id, state.entries.get(entry.id)!);
        this.upsert(candidate, entry, true, true);
      }
    } catch (error) {
      this.invalidate(state, error);
      return;
    }
    this.cancel(state);
    state.windowId = candidate.windowId;
    state.entries = candidate.entries;
    state.tombstones = candidate.tombstones;
    state.cursor = candidate.cursor;
    state.watermark = candidate.watermark;
    state.journal = candidate.journal;
    state.stale = false;
    state.error = "";
  }

  private consume(state: PageState, source: MainHistorySource): void {
    const journal = source.journal;
    if (!journal || source.journalError || state.watermark === null) throw new HistoryInvalidated(source.journalError || "主聊天更新记录不可用。");
    if (journal.overflowed || compareDecimal(journal.droppedThrough, state.watermark) > 0
      || compareDecimal(journal.through, state.watermark) < 0) throw new HistoryInvalidated("主聊天更新记录丢失或溢出；从可信窗口重基。");
    let expected = plusOne(state.watermark);
    const records = journal.records.filter(record => compareDecimal(record.sequence, state.watermark!) > 0);
    for (const record of records) {
      if (record.sequence !== expected) throw new HistoryInvalidated("主聊天更新记录存在序号缺口；从可信窗口重基。");
      expected = plusOne(expected);
    }
    if (expected !== plusOne(journal.through)) throw new HistoryInvalidated("主聊天更新记录未连续到当前水位；从可信窗口重基。");
    const candidate = copy(state);
    for (const record of records) {
      this.apply(candidate, record);
      candidate.journal.set(record.sequence, record);
    }
    for (const sequence of [...candidate.journal.keys()].slice(0, Math.max(0, candidate.journal.size - MAX_JOURNAL_RECORDS))) candidate.journal.delete(sequence);
    state.entries = candidate.entries;
    state.tombstones = candidate.tombstones;
    state.journal = candidate.journal;
    state.watermark = journal.through;
    this.wake(state);
  }

  private apply(state: PageState, record: MainHistoryUpdate): void {
    if (record.kind === "invalidate") {
      if (record.botId === null || record.botId === state.context.botId) throw new HistoryInvalidated("主聊天历史失效；从可信窗口重基。");
    } else if (record.botId === state.context.botId) {
      if (record.kind === "upsert") this.upsert(state, record.entry, true, false);
      else this.remove(state, record.id, record.seq, record.rev);
    }
  }

  private upsert(state: PageState, incoming: ChatEntry, live: boolean, allowOlder: boolean): void {
    if (incoming.botId !== state.context.botId || local(incoming)) return;
    if (!Number.isSafeInteger(incoming.seq) || incoming.seq <= 0) throw new HistoryInvalidated("主聊天消息序号无效。");
    if (incoming.data.removed === true) {
      this.remove(state, incoming.id, incoming.seq, incoming.rev ?? null);
      return;
    }
    const previous = state.entries.get(incoming.id);
    const tombstone = state.tombstones.get(incoming.id);
    if (previous && previous.seq !== incoming.seq || tombstone?.seq != null && tombstone.seq !== incoming.seq) throw new HistoryInvalidated("主聊天同一消息 ID 的序号发生变化。");
    if (!previous && !tombstone && !allowOlder && state.cursor != null && compareDecimal(String(incoming.seq), state.cursor) < 0) return;
    if (tombstone && (tombstone.rev === null || incoming.rev === undefined || incoming.rev <= tombstone.rev)) return;
    if (previous?.rev !== undefined && (incoming.rev === undefined || incoming.rev < previous.rev)) return;
    if (previous && !live && (incoming.rev === undefined || previous.rev === undefined || incoming.rev === previous.rev)) return;
    state.tombstones.delete(incoming.id);
    state.entries.set(incoming.id, incoming);
  }

  private remove(state: PageState, id: string, seq: number | null, rev: number | null): void {
    const previous = state.entries.get(id);
    const old = state.tombstones.get(id);
    if (seq !== null && (previous && previous.seq !== seq || old?.seq != null && old.seq !== seq)) throw new HistoryInvalidated("主聊天撤回记录与已缓存消息序号不一致。");
    if (rev !== null && Math.max(previous?.rev ?? -1, old?.rev ?? -1) > rev) return;
    state.entries.delete(id);
    state.tombstones.set(id, { seq: seq ?? previous?.seq ?? old?.seq ?? null, rev: old?.rev === null ? null : rev });
  }

  messages(source: MainHistorySource): ChatEntry[] {
    const state = this.state(source);
    const rows = state.windowId === null ? source.live.filter(entry => !local(entry) && entry.data.removed !== true) : [...state.entries.values()];
    const nonces = new Set(rows.filter(entry => entry.kind === "user").map(entry => entry.data.clientNonce).filter(Boolean));
    const optimistic = source.live.filter(entry => entry.botId === source.context.botId && local(entry)
      && !nonces.has(entry.data.clientNonce) && !nonces.has(entry.id.slice("local-".length)));
    return [...rows, ...optimistic].sort((left, right) => Number(local(left)) - Number(local(right)) || left.seq - right.seq || left.id.localeCompare(right.id));
  }

  status(source: MainHistorySource) {
    const state = this.state(source);
    return { loading: source.initialLoading, loadingOlder: state.loading || source.loading && !source.initialLoading,
      hasOlder: usable(source) && !state.stale && state.cursor != null, error: state.error || source.error,
      olderError: !!state.error || state.stale,
      ...(source.unavailableReason ? { olderUnavailableReason: source.unavailableReason } : {}) };
  }

  async load(source: MainHistorySource, read: (context: MainHistoryContext, beforeSeq: string) => Promise<MainHistoryPage>, isCurrent: () => boolean): Promise<void> {
    const state = this.state(source);
    if (!source.online || !usable(source) || state.stale || state.loading || source.loading || state.cursor == null || !isCurrent()) return;
    const context = { ...source.context };
    const cursor = state.cursor;
    const request = ++state.request;
    const startWatermark = state.watermark!;
    const baseline = copy(state);
    const deadline = Date.now() + PAGE_READ_DEADLINE_MS;
    const current = () => request === state.request && identityKey(state.context) === identityKey(context) && isCurrent();
    state.loading = true;
    state.error = "";
    this.changed();
    try {
      const page = await read(context, cursor);
      if (!current()) return;
      if (page.windowId !== context.windowId || compareDecimal(page.updatesThrough, startWatermark) < 0) throw new Error("主聊天历史页的窗口或更新水位不匹配。");
      await this.waitForJournal(state, page.updatesThrough, current, deadline);
      if (!current() || state.stale) return;
      const replay = [...state.journal.values()].filter(record => compareDecimal(record.sequence, startWatermark) > 0);
      let expected = plusOne(startWatermark);
      for (const record of replay) {
        if (record.sequence !== expected) throw new HistoryInvalidated("主聊天页等待期间更新记录已丢失；从可信窗口重基。");
        expected = plusOne(expected);
      }
      if (expected !== plusOne(state.watermark!)) throw new HistoryInvalidated("主聊天页等待期间更新记录未连续；从可信窗口重基。");
      const candidate = { ...baseline, cursor: page.beforeSeq };
      for (const entry of page.entries) this.upsert(candidate, entry, false, true);
      for (const record of replay) if (compareDecimal(record.sequence, page.updatesThrough) <= 0) this.apply(candidate, record);
      for (const id of page.removedIds) if (!candidate.tombstones.has(id)) this.remove(candidate, id, null, null);
      for (const record of replay) if (compareDecimal(record.sequence, page.updatesThrough) > 0) this.apply(candidate, record);
      for (const entry of state.entries.values()) this.upsert(candidate, entry, true, false);
      for (const [id, tombstone] of state.tombstones) this.remove(candidate, id, tombstone.seq, tombstone.rev);
      if (!current()) return;
      state.entries = candidate.entries;
      state.tombstones = candidate.tombstones;
      state.cursor = page.beforeSeq;
      state.error = "";
    } catch (error) {
      if (current()) {
        if (error instanceof HistoryInvalidated) this.invalidate(state, error);
        else state.error = error instanceof Error ? error.message : String(error);
      }
      throw error;
    } finally {
      if (request === state.request) state.loading = false;
      this.changed();
    }
  }

  private async waitForJournal(state: PageState, through: string, current: () => boolean, deadline: number): Promise<void> {
    if (state.watermark !== null && compareDecimal(state.watermark, through) >= 0) return;
    const remaining = deadline - Date.now();
    if (remaining <= 0) throw new Error("主聊天更新记录未在读取期限内追上历史页；保留现有历史，可显式重试。");
    await new Promise<void>((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout>;
      const finish = (error?: Error) => {
        clearTimeout(timer);
        state.waiters.delete(check);
        if (error) reject(error); else resolve();
      };
      const check = () => {
        if (!current() || state.stale) return finish(new Error("主聊天目标或窗口已失效，丢弃迟到页。"));
        if (state.watermark !== null && compareDecimal(state.watermark, through) >= 0) finish();
      };
      state.waiters.add(check);
      timer = setTimeout(() => finish(new Error("主聊天更新记录未在读取期限内追上历史页；保留现有历史，可显式重试。")), remaining);
      check();
    });
  }

  private wake(state: PageState): void {
    for (const waiter of [...state.waiters]) waiter();
  }
}

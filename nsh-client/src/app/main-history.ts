import type { ChatEntry } from "../features/chat/contracts";

export const MAIN_HISTORY_PAGE_SIZE = 100;
const MAX_TRACKED_BOTS = 64;

export interface MainHistoryContext {
  sessionId: string;
  botId: string;
  generation: string;
  historyGeneration: string;
}

export interface MainHistorySource {
  context: MainHistoryContext;
  live: readonly ChatEntry[];
  beforeSeq: string | null;
  online: boolean;
  initialLoading: boolean;
  refetching: boolean;
  loading: boolean;
  error: string;
  unavailableReason: string;
}

export interface MainHistoryPage {
  entries: readonly ChatEntry[];
  beforeSeq: string | null;
}

interface PageState {
  context: MainHistoryContext;
  entries: Map<string, ChatEntry>;
  cursor: string | null | undefined;
  loading: boolean;
  error: string;
  request: number;
  refetching: boolean;
}

function stateKey(context: MainHistoryContext): string {
  return JSON.stringify([context.sessionId, context.botId]);
}

function contextKey(context: MainHistoryContext): string {
  return JSON.stringify([context.generation, context.historyGeneration]);
}

function local(entry: ChatEntry): boolean {
  return entry.local === true || entry.id.startsWith("local-");
}

export class MainHistoryPages {
  private states = new Map<string, PageState>();

  constructor(private readonly changed: () => void) {}

  private state(source: MainHistorySource): PageState {
    const key = stateKey(source.context);
    let state = this.states.get(key);
    if (state) {
      if (contextKey(state.context) !== contextKey(source.context)) {
        state.request++;
        state.context = { ...source.context };
        state.cursor = undefined;
        state.loading = false;
        state.error = "";
      }
    } else {
      if (this.states.size >= MAX_TRACKED_BOTS) {
        const unused = [...this.states].find(([, candidate]) => !candidate.loading);
        if (!unused) throw new Error("已打开的 Bot 历史过多；当前读取仍在进行。");
        this.states.delete(unused[0]);
      }
      state = { context: { ...source.context }, entries: new Map(), cursor: undefined, loading: false, error: "", request: 0, refetching: false };
      this.states.set(key, state);
    }
    if (source.refetching && !state.refetching) {
      state.request++;
      state.loading = false;
      state.error = "";
      state.cursor = undefined;
      state.refetching = true;
    } else if (!source.initialLoading && state.refetching) {
      if (source.online && !source.error) {
        state.entries.clear();
        state.cursor = undefined;
      }
      state.refetching = false;
    }
    if (!source.initialLoading && state.cursor === undefined && !source.unavailableReason) state.cursor = source.beforeSeq;
    for (const entry of source.live) this.upsert(state, entry, true);
    return state;
  }

  private upsert(state: PageState, entry: ChatEntry, live: boolean): void {
    if (entry.botId !== state.context.botId || local(entry)) return;
    const previous = state.entries.get(entry.id);
    if (previous && previous.seq !== entry.seq) throw new Error("主聊天同一消息 ID 的序号发生变化。");
    if (previous && (entry.rev ?? 0) < (previous.rev ?? 0)) return;
    if (previous && !live && (entry.rev ?? 0) === (previous.rev ?? 0)) return;
    state.entries.set(entry.id, entry);
  }

  messages(source: MainHistorySource): ChatEntry[] {
    const state = this.state(source);
    const nonces = new Set([...state.entries.values()].filter(entry => entry.kind === "user").map(entry => entry.data.clientNonce).filter(Boolean));
    const optimistic = source.live.filter(entry => entry.botId === source.context.botId && local(entry)
      && !nonces.has(entry.data.clientNonce) && !nonces.has(entry.id.slice("local-".length)));
    return [...state.entries.values(), ...optimistic].filter(entry => entry.data.removed !== true)
      .sort((left, right) => Number(local(left)) - Number(local(right)) || left.seq - right.seq || left.id.localeCompare(right.id));
  }

  status(source: MainHistorySource) {
    const state = this.state(source);
    return {
      loading: source.initialLoading,
      loadingOlder: state.loading || source.loading && !source.initialLoading,
      hasOlder: !source.initialLoading && !source.unavailableReason && state.cursor != null,
      error: state.error || source.error,
      olderError: !!state.error,
      ...(source.unavailableReason ? { olderUnavailableReason: source.unavailableReason } : {}),
    };
  }

  async load(source: MainHistorySource, read: (context: MainHistoryContext, beforeSeq: string) => Promise<MainHistoryPage>, isCurrent: () => boolean): Promise<void> {
    const state = this.state(source);
    if (state.loading || source.loading || source.initialLoading || source.unavailableReason || !state.cursor || !isCurrent()) return;
    const context = { ...source.context };
    const cursor = state.cursor;
    const request = ++state.request;
    state.loading = true;
    state.error = "";
    this.changed();
    try {
      const page = await read(context, cursor);
      if (request !== state.request || !isCurrent()) return;
      const merged = { ...state, entries: new Map(state.entries) };
      for (const entry of page.entries) this.upsert(merged, entry, false);
      state.entries = merged.entries;
      state.cursor = page.beforeSeq;
    } catch (error) {
      if (request === state.request && isCurrent()) state.error = error instanceof Error ? error.message : String(error);
      throw error;
    } finally {
      if (request === state.request) {
        state.loading = false;
        this.changed();
      }
    }
  }
}

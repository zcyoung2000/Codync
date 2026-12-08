import { expect, test } from "nsh/test";
import { MainHistoryPages, type MainHistoryPage, type MainHistorySource } from "../../src/app/main-history";
import { mainHistorySource, readMainHistoryPage } from "../../src/app/main-history-adapter";
import type { ChatEntry } from "../../src/features/chat/contracts";
import { object, type Json, type JsonObject } from "../../src/features/contracts";

function entry(seq: number, rev = 1, text = `message-${seq}`): ChatEntry {
  return { id: `entry-${seq}`, botId: "bot-a", seq, rev, kind: "user", text, data: {} };
}

function entries(start: number, end: number): ChatEntry[] {
  return Array.from({ length: end - start + 1 }, (_, index) => entry(start + index));
}

function source(live: readonly ChatEntry[] = entries(201, 400), changes: Partial<MainHistorySource> = {}): MainHistorySource {
  return { context: { sessionId: "fixture", botId: "bot-a", generation: "3", historyGeneration: "7" }, live,
    beforeSeq: "201", online: true, initialLoading: false, refetching: false, loading: false, error: "", unavailableReason: "", ...changes };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(accept => { resolve = accept; });
  return { promise, resolve };
}

function page(rows: readonly ChatEntry[], beforeSeq: string | null): JsonObject {
  return { target: { botId: "bot-a", historyGeneration: "7" }, entries: rows as unknown as Json[], exhausted: beforeSeq === null,
    nextCursor: beforeSeq === null ? null : { botId: "bot-a", historyGeneration: "7", beforeSeq } };
}

test("main page data remains visible beyond the native 200-row live projection", async () => {
  const pages = new MainHistoryPages(() => {});
  const current = source();
  const requested: string[] = [];
  const read = async (_context: unknown, beforeSeq: string): Promise<MainHistoryPage> => {
    requested.push(beforeSeq);
    return beforeSeq === "201" ? { entries: entries(101, 200), beforeSeq: "101" } : { entries: entries(1, 100), beforeSeq: null };
  };
  expect(pages.messages(current).length).toBe(200);
  await pages.load(current, read, () => true);
  await pages.load(current, read, () => true);
  expect(pages.messages(current).map(row => row.seq)).toEqual(entries(1, 400).map(row => row.seq));
  expect(pages.status(current).hasOlder).toBe(false);
  await pages.load(current, read, () => true);
  expect(requested).toEqual(["201", "101"]);
  expect(pages.messages(source(entries(202, 401))).length).toBe(401);
});

test("late pages preserve newer revisions and explicit live tombstones and replace confirmed optimistic nonces", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  const waiting = deferred<MainHistoryPage>();
  const pending = pages.load(original, () => waiting.promise, () => true);
  const updated = entry(100, 5, "new SSE copy");
  const removed = { ...entry(101, 9), data: { removed: true } };
  const current = source([entry(201), updated, removed]);
  pages.messages(current);
  waiting.resolve({ entries: [entry(100, 2), entry(101, 2)], beforeSeq: null });
  await pending;
  expect(pages.messages(current).map(row => row.text)).toEqual(["new SSE copy", "message-201"]);
  const confirmed = { ...entry(202), data: { clientNonce: "nonce" } };
  const optimistic = { ...entry(0), id: "local-nonce", local: true, data: { clientNonce: "nonce" } };
  expect(pages.messages(source([confirmed, optimistic])).some(row => row.id === optimistic.id)).toBe(false);
});

test("failed pages keep the displayed window and cursor without automatically retrying", async () => {
  const pages = new MainHistoryPages(() => {});
  const current = source([entry(201)]);
  let reads = 0;
  const fail = async (): Promise<MainHistoryPage> => { reads++; throw new Error("offline fixture"); };
  await expect(pages.load(current, fail, () => true)).rejects.toThrow();
  expect(pages.messages(current).map(row => row.seq)).toEqual([201]);
  expect(pages.status(current)).toEqual({ loading: false, loadingOlder: false, hasOlder: true, error: "offline fixture", olderError: true });
  pages.status(current); pages.messages(current);
  expect(reads).toBe(1);
  let retried = "";
  await pages.load(current, async (_context, cursor) => { retried = cursor; return { entries: [], beforeSeq: null }; }, () => true);
  expect(retried).toBe("201");
  expect(pages.status(current).error).toBe("");
});

test("same-chat refetch keeps rows while loading then replaces the old window and cursor", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await pages.load(original, async () => ({ entries: [entry(100)], beforeSeq: "100" }), () => true);
  const refreshing = source([], { context: { ...original.context, generation: "4", historyGeneration: "8" }, initialLoading: true, refetching: true });
  expect(pages.messages(refreshing).map(row => row.seq)).toEqual([100, 201]);
  expect(pages.status(refreshing).hasOlder).toBe(false);
  let reads = 0;
  await pages.load(refreshing, async () => { reads++; return { entries: [], beforeSeq: null }; }, () => true);
  expect(reads).toBe(0);
  const refreshed = { ...refreshing, initialLoading: false, refetching: false, live: [entry(500)], beforeSeq: "500" };
  expect(pages.messages(refreshed).map(row => row.seq)).toEqual([500]);
  await pages.load(refreshed, async (_context, cursor) => { expect(cursor).toBe("500"); return { entries: [], beforeSeq: null }; }, () => true);
});

test("one read is admitted per window and switched Bot or history identity rejects late rows", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  const waiting = deferred<MainHistoryPage>();
  let reads = 0;
  const read = () => { reads++; return waiting.promise; };
  const pending = pages.load(original, read, () => true);
  await pages.load(original, read, () => true);
  expect(reads).toBe(1);
  const switched = source([{ ...entry(900), botId: "bot-b" }], { context: { ...original.context, botId: "bot-b", generation: "4", historyGeneration: "8" }, beforeSeq: "900" });
  expect(pages.messages(switched).map(row => row.botId)).toEqual(["bot-b"]);
  waiting.resolve({ entries: [entry(100)], beforeSeq: null });
  await pending;
  expect(pages.messages(switched).map(row => row.seq)).toEqual([900]);
  expect(pages.status(switched).loadingOlder).toBe(false);
});

test("bootstrap uses trusted native history fields and refuses a clipped or unidentified window", () => {
  const state: JsonObject = { sessionId: "fixture", generation: "3", selecting: false, snapshot: { selectedBot: "bot-a", historyGeneration: "7",
    messages: [], history: { beforeSeq: "201", exhausted: false }, truncated: { messages: false, traceMessages: false } } };
  const trusted = mainHistorySource(state, [entry(250)]);
  expect(trusted.beforeSeq).toBe("201");
  expect(trusted.context.historyGeneration).toBe("7");
  const clipped = mainHistorySource({ ...state, snapshot: { ...object(state.snapshot), truncated: { messages: true } } }, [entry(250)]);
  expect(clipped.beforeSeq).toBe(null);
  expect(clipped.unavailableReason.length > 0).toBe(true);
  const missing = mainHistorySource({ ...state, snapshot: { ...object(state.snapshot), historyGeneration: null } }, [entry(250)]);
  expect(missing.beforeSeq).toBe(null);
  expect(missing.context.historyGeneration).toBe("");
  const pages = new MainHistoryPages(() => {});
  expect(pages.status(clipped).hasOlder).toBe(false);
  const clippedEntry = mainHistorySource({ ...state, snapshot: { ...object(state.snapshot), messages: [{ id: "entry-201", truncated: true }] } }, [entry(250)]);
  expect(clippedEntry.beforeSeq).toBe(null);
  expect(pages.status(clippedEntry).hasOlder).toBe(false);
});

test("Bot and session caches stay isolated and selection alone does not erase a retained main window", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await pages.load(original, async () => ({ entries: [entry(100)], beforeSeq: "100" }), () => true);
  const selecting = { ...original, initialLoading: true };
  expect(pages.messages(selecting).map(row => row.seq)).toEqual([100, 201]);
  const other = source([{ ...entry(900), botId: "bot-b" }], { context: { ...original.context, botId: "bot-b", generation: "4", historyGeneration: "8" } });
  expect(pages.messages(other).map(row => row.seq)).toEqual([900]);
  const returned = source([entry(202)], { context: { ...original.context, generation: "5", historyGeneration: "9" } });
  expect(pages.messages(returned).map(row => row.seq)).toEqual([100, 201, 202]);
  const otherSession = source([entry(500)], { context: { ...returned.context, sessionId: "new-session" } });
  expect(pages.messages(otherSession).map(row => row.seq)).toEqual([500]);
});

test("refetch invalidates a pending page and failed refetch preserves the old rows", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  const waiting = deferred<MainHistoryPage>();
  const pending = pages.load(original, () => waiting.promise, () => true);
  const refreshing = { ...original, initialLoading: true, refetching: true, live: [] };
  expect(pages.messages(refreshing).map(row => row.seq)).toEqual([201]);
  waiting.resolve({ entries: [entry(100)], beforeSeq: null });
  await pending;
  expect(pages.status(refreshing).loadingOlder).toBe(false);
  const failed = { ...original, online: false, error: "refetch failed" };
  expect(pages.messages(failed).map(row => row.seq)).toEqual([201]);
  expect(pages.status(failed).error).toBe("refetch failed");
});

test("a conflicting ID rejects a whole page without partially changing the retained window or cursor", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await expect(pages.load(original, async () => ({ entries: [entry(100), { ...entry(150), id: "entry-201" }], beforeSeq: "100" }), () => true)).rejects.toThrow();
  expect(pages.messages(original).map(row => row.seq)).toEqual([201]);
  await pages.load(original, async (_context, cursor) => { expect(cursor).toBe("201"); return { entries: [], beforeSeq: null }; }, () => true);
});

test("the isolated candidate adapter uses only mainHistory and trusts raw-page cursor completion rather than visible row count", async () => {
  const calls: { method: string; body: JsonObject }[] = [];
  const context = source().context;
  const result = await readMainHistoryPage(async (method, body) => { calls.push({ method, body }); return page([], "101"); }, context, "201");
  expect(result).toEqual({ entries: [], beforeSeq: "101" });
  expect(calls).toEqual([{ method: "mainHistory", body: { botId: "bot-a", cursor: { botId: "bot-a", historyGeneration: "7", beforeSeq: "201" }, limit: 100 } }]);
  expect(await readMainHistoryPage(async () => page([entry(100)], null), context, "101")).toEqual({ entries: [entry(100)], beforeSeq: null });
});

test("the isolated candidate adapter rejects foreign owners, bad ordering, duplicate identities and invalid cursor envelopes", async () => {
  const context = source().context;
  const valid = page([entry(100)], "100");
  const invalid: JsonObject[] = [
    { ...valid, target: { botId: "bot-b", historyGeneration: "7" } },
    { ...valid, target: { botId: "bot-a", historyGeneration: "8" } },
    { ...valid, entries: [{ ...entry(100), botId: "bot-b" }] as unknown as Json[] },
    { ...valid, entries: [entry(101), entry(100)] as unknown as Json[] },
    { ...valid, entries: [entry(100), { ...entry(101), id: "entry-100" }] as unknown as Json[] },
    { ...valid, entries: [{ ...entry(100), truncated: true }] as unknown as Json[] },
    { ...valid, nextCursor: { ...object(valid.nextCursor), historyGeneration: "8" } },
    { ...valid, nextCursor: { ...object(valid.nextCursor), beforeSeq: "201" } },
    { ...valid, nextCursor: { ...object(valid.nextCursor), beforeSeq: "150" } },
    { ...valid, exhausted: true },
  ];
  for (const value of invalid) await expect(readMainHistoryPage(async () => value, context, "201")).rejects.toThrow();
});

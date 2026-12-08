import { expect, test } from "nsh/test";
import { MainHistoryPages, type MainHistoryPage, type MainHistorySource, type MainHistoryUpdate } from "../../src/app/main-history";
import { mainHistorySource, readMainHistoryPage } from "../../src/app/main-history-adapter";
import type { ChatEntry } from "../../src/features/chat/contracts";
import { object, type Json, type JsonObject } from "../../src/features/contracts";

function entry(seq: number, rev = 1, text = `message-${seq}`, botId = "bot-a"): ChatEntry {
  return { id: `entry-${seq}`, botId, seq, rev, kind: "user", text, data: {} };
}

function entries(start: number, end: number): ChatEntry[] {
  return Array.from({ length: end - start + 1 }, (_, index) => entry(start + index));
}

function source(live: readonly ChatEntry[] = entries(201, 400), changes: Partial<MainHistorySource> = {}): MainHistorySource {
  const context = { sessionId: "fixture", botId: "bot-a", generation: "3", historyGeneration: "7", windowId: "10" };
  return {
    context, live, window: { botId: "bot-a", historyGeneration: "7", windowId: "10", beforeSeq: "201" },
    journal: { through: "0", droppedThrough: "0", overflowed: false, records: [] }, journalError: "",
    mainChat: true, online: true, initialLoading: false, loading: false, error: "", unavailableReason: "", ...changes,
  };
}

function result(rows: readonly ChatEntry[], beforeSeq: string | null, changes: Partial<MainHistoryPage> = {}): MainHistoryPage {
  return { entries: rows, removedIds: [], beforeSeq, windowId: "10", updatesThrough: "0", ...changes };
}

function wirePage(rows: readonly ChatEntry[], beforeSeq: string | null, changes: JsonObject = {}): JsonObject {
  return {
    target: { botId: "bot-a", historyGeneration: "7" }, windowId: "10", updatesThrough: "0",
    entries: rows as unknown as Json[], removedIds: [], exhausted: beforeSeq === null,
    nextCursor: beforeSeq === null ? null : { botId: "bot-a", historyGeneration: "7", beforeSeq }, ...changes,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(accept => { resolve = accept; });
  return { promise, resolve };
}

function journal(through: string, records: MainHistoryUpdate[], changes: Partial<NonNullable<MainHistorySource["journal"]>> = {}) {
  return { through, droppedThrough: "0", overflowed: false, records, ...changes };
}

test("trusted initial window and old pages preserve the full transcript beyond the live 200 rows", async () => {
  const pages = new MainHistoryPages(() => {});
  const current = source();
  const requested: string[] = [];
  const read = async (_context: unknown, beforeSeq: string): Promise<MainHistoryPage> => {
    requested.push(beforeSeq);
    return beforeSeq === "201" ? result(entries(101, 200), "101") : result(entries(1, 100), null);
  };
  expect(pages.messages(current).length).toBe(200);
  await pages.load(current, read, () => true);
  await pages.load(current, read, () => true);
  expect(pages.messages(current).map(row => row.seq)).toEqual(entries(1, 400).map(row => row.seq));
  expect(pages.status(current).hasOlder).toBe(false);
  expect(requested).toEqual(["201", "101"]);
});

test("successful refetch swaps the complete window while failed refetch preserves retained rows and cursor", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await pages.load(original, async () => result([entry(100)], "100"), () => true);
  const failed = source([], {
    context: { ...original.context, generation: "4", historyGeneration: "8" },
    window: { ...original.window!, historyGeneration: "8" }, online: false, error: "reload failed",
  });
  expect(pages.messages(failed).map(row => row.seq)).toEqual([100, 201]);
  const restored = { ...failed, online: true, error: "", journal: journal("0", []) };
  expect(pages.status(restored).hasOlder).toBe(true);
  let retried = "";
  await pages.load(restored, async (context, cursor) => {
    retried = cursor;
    expect(context.historyGeneration).toBe("8");
    return result([], null);
  }, () => true);
  expect(retried).toBe("100");

  const refreshed = source([entry(500)], {
    context: { sessionId: "fixture", botId: "bot-a", generation: "5", historyGeneration: "9", windowId: "11" },
    window: { botId: "bot-a", historyGeneration: "9", windowId: "11", beforeSeq: "500" },
    journal: journal("0", []),
  });
  expect(pages.messages(refreshed).map(row => row.seq)).toEqual([500]);
});

test("journal upserts preserve newer revisions and removals remain tombstones against late pages", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  pages.messages(original);
  const removal: MainHistoryUpdate = { sequence: "1", botId: "bot-a", kind: "remove", id: "entry-100", seq: 100, rev: 5 };
  const newer: MainHistoryUpdate = { sequence: "2", botId: "bot-a", kind: "upsert", entry: entry(201, 9, "latest") };
  const updated = source([entry(201, 2, "stale poll")], { journal: journal("2", [removal, newer]) });
  pages.messages(updated);
  const pending = deferred<MainHistoryPage>();
  const load = pages.load(updated, () => pending.promise, () => true);
  pending.resolve(result([entry(100, 4)], null, { updatesThrough: "2" }));
  await load;
  expect(pages.messages(updated).map(row => row.text)).toEqual(["latest"]);
});

test("page watermark waits for contiguous polls before publishing data", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  pages.messages(original);
  const pending = pages.load(original, async () => result([entry(100), entry(150)], null, { updatesThrough: "1" }), () => true);
  const update: MainHistoryUpdate = { sequence: "1", botId: "bot-a", kind: "upsert", entry: entry(150, 2, "during-read") };
  const current = source([entry(201)], { journal: journal("1", [update]) });
  expect(pages.messages(current).map(row => row.seq)).toEqual([201]);
  await pending;
  expect(pages.messages(current).map(row => row.seq)).toEqual([100, 150, 201]);
});

test("overflow rebases from the delivered window and cancels an older pending page", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  pages.messages(original);
  await pages.load(original, async () => result([entry(100)], "100"), () => true);
  const waiting = deferred<MainHistoryPage>();
  const pending = pages.load(original, () => waiting.promise, () => true);
  const overflow = source([entry(201)], {
    journal: journal("40", [], { droppedThrough: "8", overflowed: true }),
  });
  expect(pages.messages(overflow).map(row => row.seq)).toEqual([201]);
  waiting.resolve(result([entry(100)], null));
  await pending;
  expect(pages.messages(overflow).map(row => row.seq)).toEqual([201]);
  expect(pages.status(overflow).hasOlder).toBe(true);
});

test("initial cursor comes only from the delivered native window, including clipped 200-row projections", () => {
  const state: JsonObject = { sessionId: "fixture", generation: "3", selecting: false, snapshot: {
    selectedBot: "bot-a", historyGeneration: "7", messages: [],
    history: { window: { botId: "bot-a", historyGeneration: "7", windowId: "10", beforeSeq: "201" },
      updates: { through: "0", droppedThrough: "0", overflowed: false, records: [] } },
    truncated: { messages: true, traceMessages: true },
  } };
  const trusted = mainHistorySource(state, [entry(250)]);
  expect(trusted.window?.beforeSeq).toBe("201");
  expect(trusted.context.historyGeneration).toBe("7");
  expect(trusted.unavailableReason).toBe("");
  const missing = mainHistorySource({ ...state, snapshot: { ...object(state.snapshot), history: { updates: { through: "0", droppedThrough: "0", overflowed: false, records: [] } } } }, [entry(250)]);
  expect(missing.window).toBe(null);
  expect(missing.unavailableReason.length > 0).toBe(true);
});

test("main history adapter validates the frozen target, window, cursor and update watermark", async () => {
  const calls: { method: string; body: JsonObject }[] = [];
  const context = source().context;
  const value = await readMainHistoryPage(async (method, body) => {
    calls.push({ method, body });
    return wirePage([], "101");
  }, context, "201");
  expect(value).toEqual({ entries: [], removedIds: [], beforeSeq: "101", windowId: "10", updatesThrough: "0" });
  expect(calls).toEqual([{ method: "mainHistory", body: { botId: "bot-a", cursor: { botId: "bot-a", historyGeneration: "7", beforeSeq: "201" }, limit: 100 } }]);
  const malformed: JsonObject[] = [
    wirePage([], "101", { windowId: "11" }),
    wirePage([], "101", { updatesThrough: "invalid" }),
    wirePage([], "201"),
    wirePage([], "101", { target: { botId: "bot-a", historyGeneration: "8" } }),
  ];
  for (const item of malformed) await expect(readMainHistoryPage(async () => item, context, "201")).rejects.toThrow();
});

test("missing journal records preserve the old presentation without a window then rebase and discard late pages", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await pages.load(original, async () => result([entry(100)], "100"), () => true);
  const waiting = deferred<MainHistoryPage>();
  const pending = pages.load(original, () => waiting.promise, () => true);
  const gap = source([], { window: null, unavailableReason: "window unavailable", journal: journal("2", []) });
  expect(pages.messages(gap).map(row => row.seq)).toEqual([100, 201]);
  expect(pages.status(gap).olderError).toBe(true);
  waiting.resolve(result([entry(50)], null));
  await pending;
  const restored = source([entry(201)], { journal: journal("2", []) });
  expect(pages.messages(restored).map(row => row.seq)).toEqual([201]);
  expect(pages.status(restored).olderError).toBe(false);
});

test("unselected Bot caches consume updates and other-Bot records advance their watermark", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await pages.load(original, async () => result([entry(100)], "100"), () => true);
  const other = source([entry(900, 1, "other", "bot-b")], {
    context: { ...original.context, botId: "bot-b", generation: "4", historyGeneration: "8", windowId: "11" },
    window: { botId: "bot-b", historyGeneration: "8", windowId: "11", beforeSeq: "900" },
    journal: journal("2", [
      { sequence: "1", botId: "bot-a", kind: "upsert", entry: entry(100, 3, "background update") },
      { sequence: "2", botId: "bot-b", kind: "upsert", entry: entry(900, 2, "other update", "bot-b") },
    ]),
  });
  pages.observe(other);
  const returned = source([entry(201)], { journal: other.journal,
    context: { ...original.context, generation: "5", historyGeneration: "9" },
    window: { ...original.window!, historyGeneration: "9" } });
  expect(pages.messages(returned).map(row => row.text)).toEqual(["background update", "message-201"]);
});

test("known removals require a newer revision and unknown removals survive until a successful new window", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  await pages.load(original, async () => result([entry(100)], "100"), () => true);
  const records: MainHistoryUpdate[] = [
    { sequence: "1", botId: "bot-a", kind: "remove", id: "entry-100", seq: 100, rev: 3 },
    { sequence: "2", botId: "bot-a", kind: "upsert", entry: entry(100, 3) },
  ];
  const removed = source([entry(201)], { journal: journal("2", records) });
  expect(pages.messages(removed).map(row => row.seq)).toEqual([201]);
  records.push({ sequence: "3", botId: "bot-a", kind: "upsert", entry: entry(100, 4) });
  const restored = source([entry(201)], { journal: journal("3", [...records]) });
  expect(pages.messages(restored).map(row => row.seq)).toEqual([100, 201]);
  records.push({ sequence: "4", botId: "bot-a", kind: "remove", id: "entry-100", seq: 100, rev: null });
  records.push({ sequence: "5", botId: "bot-a", kind: "upsert", entry: entry(100, 99) });
  const unknown = source([entry(201)], { journal: journal("5", [...records]) });
  expect(pages.messages(unknown).map(row => row.seq)).toEqual([201]);
  const fresh = source([entry(100, 99), entry(201)], { context: { ...original.context, windowId: "11" },
    window: { ...original.window!, windowId: "11", beforeSeq: "100" }, journal: unknown.journal });
  expect(pages.messages(fresh).map(row => row.seq)).toEqual([100, 201]);
});

test("successful window change discards a pending page even when the loading interval was never observed", async () => {
  const pages = new MainHistoryPages(() => {});
  const original = source([entry(201)]);
  const waiting = deferred<MainHistoryPage>();
  const pending = pages.load(original, () => waiting.promise, () => true);
  const fresh = source([entry(500)], { context: { ...original.context, windowId: "11" },
    window: { ...original.window!, windowId: "11", beforeSeq: "500" } });
  expect(pages.messages(fresh).map(row => row.seq)).toEqual([500]);
  waiting.resolve(result([entry(100)], null));
  await pending;
  expect(pages.messages(fresh).map(row => row.seq)).toEqual([500]);
});

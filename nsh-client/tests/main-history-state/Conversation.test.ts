import { expect, test } from "nsh/test";
import { createConversation } from "../../src/app/conversation";
import { createStore, type NativeSession } from "../../src/app/store";
import { readContext } from "../../src/app/protocol";
import { object, type JsonObject } from "../../src/features/contracts";

function entry(botId: string, seq: number): JsonObject {
  return { id: `${botId}-${seq}`, botId, seq, rev: 1, kind: "user", text: `message-${seq}`, data: { text: `message-${seq}` } };
}

function page(botId: string, rows: JsonObject[], beforeSeq: string | null): JsonObject {
  return { target: { botId, historyGeneration: "7" }, windowId: "10", updatesThrough: "0", entries: rows, removedIds: [], exhausted: beforeSeq === null,
    nextCursor: beforeSeq === null ? null : { botId, historyGeneration: "7", beforeSeq } };
}

class MainHistorySession implements NativeSession {
  sessionId = "main-history-fixture";
  generation = "1";
  botId = "bot-a";
  historyGeneration = "7";
  windowId = "10";
  updates: JsonObject = { through: "0", droppedThrough: "0", overflowed: false, records: [] };
  pageThrough = "0";
  beforeSeq = "201";
  live = Array.from({ length: 200 }, (_, index) => entry(this.botId, 201 + index));
  reads: JsonObject[] = [];
  commands: string[] = [];
  failNext = false;
  holdNext = false;
  pending?: { body: JsonObject; context: JsonObject; resolve(value: unknown): void };

  snapshot(): JsonObject {
    return { online: true, selectedBot: this.botId, selectedThread: null, historyGeneration: this.historyGeneration,
      bots: [{ id: this.botId, name: this.botId, status: "idle", config: {} }], messages: this.live,
      traceMessages: [], history: { window: { botId: this.botId, historyGeneration: this.historyGeneration, windowId: this.windowId, beforeSeq: this.beforeSeq },
        updates: this.updates, loading: false, initialLoading: false, exhausted: false, error: "" },
      truncated: { messages: false, traceMessages: false } };
  }

  poll(): JsonObject {
    return { contract: 1, sessionId: this.sessionId, generation: this.generation, selecting: false, closed: false, commands: {}, snapshot: this.snapshot() };
  }

  command(name: string): JsonObject { this.commands.push(name); return {}; }

  answer(body: JsonObject, context: JsonObject, value: JsonObject, ok = true): JsonObject {
    return { ok, sessionId: this.sessionId, generation: body.generation, requestId: String(this.reads.length), botId: this.botId,
      method: "mainHistory", context, request: body, scope: { kind: "mainHistory", botId: body.botId, cursor: body.cursor },
      ...(ok ? { value } : { error: { message: "fixture history transport failed" } }) };
  }

  async read(method: string, body: JsonObject): Promise<unknown> {
    if (method !== "mainHistory") throw new Error(`Unexpected feature read: ${method}`);
    this.reads.push(body);
    const context = readContext(this.snapshot(), true);
    if (this.failNext) { this.failNext = false; return this.answer(body, context, {}, false); }
    if (this.holdNext) {
      this.holdNext = false;
      return new Promise(resolve => { this.pending = { body, context, resolve }; });
    }
    return this.answer(body, context, { ...page(this.botId, Array.from({ length: 100 }, (_, index) => entry(this.botId, 101 + index)), "101"), updatesThrough: this.pageThrough });
  }

  selectBot(botId: string): void {
    this.generation = String(Number(this.generation) + 1);
    this.botId = botId;
    this.historyGeneration = String(Number(this.historyGeneration) + 1);
    this.windowId = String(Number(this.windowId) + 1);
    this.beforeSeq = "901";
    this.live = Array.from({ length: 100 }, (_, index) => entry(botId, 901 + index));
  }

  release(): void {
    const held = this.pending;
    if (!held) throw new Error("No pending history read");
    this.pending = undefined;
    held.resolve(this.answer(held.body, held.context, page("bot-a", [entry("bot-a", 100)], null)));
  }

  close(): void {}
}

function fixture() {
  const native = new MainHistorySession();
  const store = createStore(native);
  const conversation = createConversation(store);
  return { native, store, conversation };
}

test("main chat reads typed page data and merges it while retaining the live window", async () => {
  const { native, store, conversation } = fixture();
  try {
    expect(conversation.messages().length).toBe(200);
    expect(conversation.history().hasOlder).toBe(true);
    await conversation.loadOlder(conversation.target()!);
    expect(native.reads).toEqual([{ botId: "bot-a", cursor: { botId: "bot-a", historyGeneration: "7", beforeSeq: "201" }, limit: 100, generation: "1" }]);
    expect(conversation.messages().map(row => row.seq)).toEqual(Array.from({ length: 300 }, (_, index) => index + 101));
    expect(native.commands).toEqual([]);
    expect(conversation.history().hasOlder).toBe(true);
  } finally { store.close(); }
});

test("failed page reads retain messages and require an explicit retry of the same cursor", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.failNext = true;
    await expect(conversation.loadOlder(conversation.target()!)).rejects.toThrow();
    expect(conversation.messages().map(row => row.seq)).toEqual(Array.from({ length: 200 }, (_, index) => index + 201));
    expect(conversation.history().error).toBe("fixture history transport failed");
    expect(conversation.history().olderError).toBe(true);
    await conversation.loadOlder(conversation.target()!);
    expect(object(native.reads[0].cursor)).toEqual(object(native.reads[1].cursor));
    expect(native.commands).toEqual([]);
    expect(conversation.history().error).toBe("");
  } finally { store.close(); }
});

test("switching Bot fences an outstanding page and never merges it into the next conversation", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.holdNext = true;
    const original = conversation.target()!;
    const pending = conversation.loadOlder(original);
    native.selectBot("bot-b");
    store.tick();
    native.release();
    await expect(pending).rejects.toThrow();
    expect(conversation.target()?.botId).toBe("bot-b");
    expect(conversation.messages().map(row => row.botId)).toEqual(Array(100).fill("bot-b"));
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("Store polls release a staged page and consume removals without a transcript render", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.pageThrough = "1";
    const pending = conversation.loadOlder(conversation.target()!);
    await Promise.resolve();
    await Promise.resolve();
    native.updates = { through: "1", droppedThrough: "0", overflowed: false,
      records: [{ sequence: "1", botId: "bot-a", kind: "remove", id: "bot-a-101", seq: 101, rev: 2 }] };
    store.tick();
    await pending;
    expect(conversation.messages().some(row => row.id === "bot-a-101")).toBe(false);
    expect(conversation.messages().length).toBe(299);
    expect(conversation.history().loadingOlder).toBe(false);
  } finally { store.close(); }
});

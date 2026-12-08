import { expect, open, test } from "nsh/test";
import { createStore } from "../../src/app/store";
import { createConversation } from "../../src/app/conversation";
import { object, type JsonObject } from "../../src/features/contracts";
import { ThreadHistoryPages } from "../../src/app/thread-history";
import type { ChatEntry, ChatTarget } from "../../src/features/chat/contracts";
import { message, threadA, threadB, ThreadHistorySession } from "./ThreadHistoryFixture";

function fixture() {
  const native = new ThreadHistorySession();
  const store = createStore(native);
  const conversation = createConversation(store);
  return { native, store, conversation };
}

function entry(id: string, seq: number, text = id): ChatEntry {
  return { id, botId: "thread-a", seq, kind: "user", text, data: {} };
}

const target: ChatTarget = { ...threadA, epoch: 1 };

test("thread pages use FeatureClient with exact target and history cursor, and stop after the empty terminal page", async () => {
  const { native, store, conversation } = fixture();
  try {
    expect(conversation.history().hasOlder).toBe(true);
    await conversation.loadOlder(conversation.target()!);
    expect(native.reads).toEqual([{ ...threadA, generation: "1", cursor: { ...threadA, historyGeneration: "7", beforeSeq: "200" }, limit: 100 }]);
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a"]);
    expect(conversation.history().hasOlder).toBe(true);
    await conversation.loadOlder(conversation.target()!);
    expect(conversation.history().hasOlder).toBe(false);
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a"]);
    await conversation.loadOlder(conversation.target()!);
    expect(native.reads.length).toBe(2);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("thread read failures retain rows and cursor until an explicit retry succeeds", async () => {
  const { native, store, conversation } = fixture();
  try {
    await conversation.loadOlder(conversation.target()!);
    native.failNext = true;
    await expect(conversation.loadOlder(conversation.target()!)).rejects.toThrow();
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a"]);
    expect(conversation.history().error).toBe("fixture history transport failed");
    store.tick(); store.tick();
    expect(native.reads.length).toBe(2);
    expect(conversation.history().hasOlder).toBe(true);
    await conversation.loadOlder(conversation.target()!);
    expect(object(native.reads[1].cursor)).toEqual(object(native.reads[2].cursor));
    expect(conversation.history().error).toBe("");
    expect(conversation.history().hasOlder).toBe(false);
  } finally { store.close(); }
});

test("thread paging serializes reads and late completion cannot load rows or loading state into another thread", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.holdNext = true;
    const original = conversation.target()!;
    const pending = conversation.loadOlder(original);
    expect(conversation.history().loadingOlder).toBe(true);
    await conversation.loadOlder(original);
    expect(native.reads.length).toBe(1);
    native.select(threadB, "8", [message("latest-b", "thread-b", 50)]); store.tick();
    expect(conversation.history().loadingOlder).toBe(false);
    expect(conversation.history().error).toBe("");
    native.release();
    await expect(pending).rejects.toThrow();
    expect(conversation.messages().map(row => row.id)).toEqual(["latest-b"]);
    expect(conversation.history().loadingOlder).toBe(false);
    expect(conversation.history().error).toBe("");
  } finally { store.close(); }
});

test("loaded pages survive returning to the same thread while a changed Runtime history generation resets only the cursor", async () => {
  const { native, store, conversation } = fixture();
  try {
    await conversation.loadOlder(conversation.target()!);
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a"]);
    native.select(threadB, "8", [message("latest-b", "thread-b", 50)]); store.tick();
    native.select(threadA, "9", [message("latest-a-new", "thread-a", 250)]); store.tick();
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a", "latest-a-new"]);
    expect(conversation.history().hasOlder).toBe(true);
    await conversation.loadOlder(conversation.target()!);
    expect(object(native.reads[1].cursor).historyGeneration).toBe("9");
    expect(object(native.reads[1].cursor).beforeSeq).toBe("250");
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a", "latest-a-new"]);
  } finally { store.close(); }
});

test("history generation invalidates same-target pages and malformed envelopes never merge", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.holdNext = true;
    const pending = conversation.loadOlder(conversation.target()!);
    native.snapshot = { ...native.snapshot, historyGeneration: "8" }; store.tick();
    native.release();
    await expect(pending).rejects.toThrow();
    expect(conversation.messages().map(row => row.id)).toEqual(["latest-a"]);
    native.holdNext = true;
    const wrong = conversation.loadOlder(conversation.target()!);
    native.release({ target: threadB, entries: [message("foreign", "thread-b", 10)], nextCursor: null, exhausted: true });
    await expect(wrong).rejects.toThrow();
    expect(conversation.messages().map(row => row.id)).toEqual(["latest-a"]);
    expect(conversation.history().hasOlder).toBe(true);
    expect(conversation.history().loadingOlder).toBe(false);
    expect(conversation.history().error.length > 0).toBe(true);
  } finally { store.close(); }
});

test("a disconnect during a thread page retains current rows and clears the pending indicator", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.holdNext = true;
    const pending = conversation.loadOlder(conversation.target()!);
    native.snapshot = { ...native.snapshot, online: false }; store.tick();
    native.release();
    await expect(pending).rejects.toThrow();
    expect(conversation.messages().map(row => row.id)).toEqual(["latest-a"]);
    expect(conversation.history().loadingOlder).toBe(false);
    native.snapshot = { ...native.snapshot, online: true }; store.tick();
    expect(native.reads.length).toBe(1);
    await conversation.loadOlder(conversation.target()!);
    expect(conversation.messages().map(row => row.id)).toEqual(["older-a", "latest-a"]);
  } finally { store.close(); }
});

test("FeatureClient rejects a mismatched thread scope without consuming the current cursor", async () => {
  const { native, store, conversation } = fixture();
  try {
    const originalAnswer = native.answer.bind(native);
    native.answer = (body, context, value, ok) => ({ ...originalAnswer(body, context, value, ok), scope: { kind: "bot", botId: "owner" } });
    await expect(conversation.loadOlder(conversation.target()!)).rejects.toThrow();
    expect(conversation.messages().map(row => row.id)).toEqual(["latest-a"]);
    expect(conversation.history().hasOlder).toBe(true);
    expect(conversation.history().loadingOlder).toBe(false);
  } finally { store.close(); }
});

test("ID merge sorts older rows and keeps the current live copy on duplicate IDs", async () => {
  const pages = new ThreadHistoryPages(() => {});
  const live = [entry("latest", 200)];
  await pages.load(target, "7", live, async () => ({ target: threadA, entries: [message("older", "thread-a", 100, "old copy")], nextCursor: null, exhausted: true }), () => true);
  expect(pages.messages(target, "7", [entry("older", 100, "fresh poll"), ...live]).map(row => [row.id, row.text])).toEqual([["older", "fresh poll"], ["latest", "latest"]]);
  expect(pages.status(target, "7", live).hasOlder).toBe(false);
});

test("the bounded live poll window cannot drop previously displayed thread rows or restore an expired local row", async () => {
  const pages = new ThreadHistoryPages(() => {});
  const local = { ...entry("local-pending", -1), local: true };
  expect(pages.messages(target, "7", [entry("live-first", 100), entry("live-second", 200), local]).length).toBe(3);
  expect(pages.messages(target, "7", [entry("live-second", 200, "updated"), entry("live-third", 300)]).map(row => [row.id, row.text])).toEqual([
    ["live-first", "live-first"], ["live-second", "updated"], ["live-third", "live-third"],
  ]);
});

test("an empty projected full page still advances its raw cursor and malformed pages preserve loaded rows", async () => {
  const pages = new ThreadHistoryPages(() => {});
  const live = [entry("latest", 200)];
  const requests: JsonObject[] = [];
  await pages.load(target, "7", live, async (_method, body) => {
    requests.push(body);
    return { target: threadA, entries: [], nextCursor: { ...threadA, historyGeneration: "7", beforeSeq: "100" }, exhausted: false };
  }, () => true);
  expect(pages.status(target, "7", live).hasOlder).toBe(true);
  const malformed = [
    { target: threadA, entries: [message("foreign", "other", 1)], nextCursor: null, exhausted: true },
    { target: threadA, entries: [message("same", "thread-a", 1), message("same", "thread-a", 2)], nextCursor: null, exhausted: true },
    { target: threadA, entries: [], nextCursor: { ...threadA, historyGeneration: "7", beforeSeq: "100" }, exhausted: false },
  ];
  for (const value of malformed) {
    await expect(pages.load(target, "7", live, async (_method, body) => { requests.push(body); return value; }, () => true)).rejects.toThrow();
    expect(pages.messages(target, "7", live).map(row => row.id)).toEqual(["latest"]);
    expect(pages.status(target, "7", live).loading).toBe(false);
    expect(object(requests[requests.length - 1].cursor).beforeSeq).toBe("100");
  }
});

test("the existing ChatPage offers explicit thread page retry and retains the loaded transcript on read failure", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 800 });
  await app.waitFor("text:fixture history transport failed");
  expect(app.enabled("text:重试加载更早消息")).toBe(true);
  expect(app.texts().join("\n")).toContain("Thread A newest");
  expect(app.count("id:chat-load-older")).toBe(1);
});

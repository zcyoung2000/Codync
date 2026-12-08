import { expect, test } from "nsh/test";
import { createConversation } from "../../src/app/conversation";
import { createStore, type NativeSession } from "../../src/app/store";
import { string, type JsonObject } from "../../src/features/contracts";

const thread = { botId: "owner", taskId: "task", threadId: "thread" };

class MainChatSession implements NativeSession {
  generation = 1;
  selectedThread: typeof thread | null = thread;
  selecting = false;
  calls: { name: string; payload: JsonObject }[] = [];
  results: JsonObject = {};
  private pending?: { id: string; generation: string };
  private sequence = 0;

  poll(): JsonObject {
    return { contract: 1, sessionId: "bot-main-fixture", generation: String(this.generation), closed: false,
      selecting: this.selecting, commands: { ...this.results }, snapshot: {
        online: true, selectedBot: "owner", selectedThread: this.selectedThread, historyGeneration: String(this.generation),
        bots: [{ id: "owner", name: "Fixture Bot", status: "idle", config: { work: [{ id: "task", thread: "thread", talk: true }] } }],
        history: { initialLoading: false, loading: false, exhausted: true, error: "" },
        messages: [{ id: "main-entry", botId: "owner", seq: 1, kind: "user", text: "Main transcript", data: {} }],
        threadMessages: [{ id: "thread-entry", botId: "thread", seq: 2, kind: "user", text: "Thread transcript", data: {} }],
      } };
  }

  command(name: string, payload: JsonObject): JsonObject {
    this.calls.push({ name, payload: { ...payload } });
    if (name === "ackCommand") { delete this.results[string(payload.id)]; return { ok: true }; }
    if (name !== "select" || payload.botId !== "owner" || this.pending) throw new Error("Unexpected fixture command");
    this.generation++;
    this.selecting = true;
    const id = String(++this.sequence);
    this.pending = { id, generation: String(this.generation) };
    this.results[id] = { pending: true };
    return { ok: true, requestId: id };
  }

  settle(ok: boolean): void {
    if (!this.pending) throw new Error("No pending main-chat selection");
    const pending = this.pending;
    this.pending = undefined;
    if (ok) this.selectedThread = null;
    this.selecting = false;
    this.results[pending.id] = { pending: false, ok, command: "select", generation: pending.generation, context: null,
      ...(ok ? {} : { error: { message: "Fixture main-chat selection refused" } }) };
  }

  async read(): Promise<never> { throw new Error("This fixture must never read a Host"); }
  close(): void {}
}

test("opening the owner Bot leaves its thread and preserves both drafts and the thread Unknown lock", async () => {
  const native = new MainChatSession();
  const store = createStore(native);
  const conversation = createConversation(store);
  try {
    const original = conversation.target()!;
    const main = { botId: "owner", epoch: original.epoch };
    store.chatSession.edit(original, { text: "Thread draft" });
    store.chatSession.edit(main, { text: "Main draft" });
    store.chatSession.retainUnconfirmed(original, { id: "original-send", target: original, outcome: "unknown", message: "Retained" });
    expect(conversation.messages().map(entry => entry.id)).toEqual(["thread-entry"]);

    const opening = store.select("owner");
    expect(native.calls).toEqual([{ name: "select", payload: { botId: "owner" } }]);
    expect(store.selectionAction()).toBe("owner");
    expect(store.online()).toBe(false);
    expect(conversation.target()?.threadId).toBe("thread");
    native.settle(true); store.tick(); await opening;

    expect(conversation.target()).toEqual({ botId: "owner", epoch: 2 });
    expect(conversation.messages().map(entry => entry.id)).toEqual(["main-entry"]);
    expect(store.chatSession.draft(conversation.target()!).text).toBe("Main draft");
    expect(store.chatSession.draft(original).text).toBe("Thread draft");
    expect(store.chatSession.sendState(original).unknown).toBe(true);
    expect(store.chatSession.sendState(conversation.target()!).unknown).toBe(false);
    expect(native.calls).toEqual([{ name: "select", payload: { botId: "owner" } }, { name: "ackCommand", payload: { id: "1" } }]);
    expect(store.selectionAction()).toBe(null);
  } finally { store.close(); }
});

test("an already open main chat is a no-op but a freshly observed same-owner thread can return", async () => {
  const native = new MainChatSession();
  native.selectedThread = null;
  const store = createStore(native);
  try {
    await store.select("owner");
    expect(native.calls).toEqual([]);
    native.selectedThread = thread;
    const opening = store.select("owner");
    expect(native.calls).toEqual([{ name: "select", payload: { botId: "owner" } }]);
    native.settle(true); store.tick(); await opening;
    expect(store.snapshot().selectedThread).toBe(null);
  } finally { store.close(); }
});

test("an unconfirmed main selection permits an explicit reselect instead of silently ignoring it", async () => {
  const native = new MainChatSession();
  native.selectedThread = null;
  native.selecting = true;
  const store = createStore(native);
  try {
    const opening = store.select("owner");
    expect(native.calls).toEqual([{ name: "select", payload: { botId: "owner" } }]);
    native.settle(true); store.tick(); await opening;
    expect(store.state().selecting).toBe(false);
    expect(store.online()).toBe(true);
  } finally { store.close(); }
});

test("a failed return keeps the thread and input until the user explicitly requests main chat again", async () => {
  const native = new MainChatSession();
  const store = createStore(native);
  const conversation = createConversation(store);
  try {
    const original = conversation.target()!;
    store.chatSession.edit(original, { text: "Unsent thread input" });
    const first = store.select("owner");
    native.settle(false); store.tick(); await first;
    expect(conversation.target()?.threadId).toBe("thread");
    expect(store.chatSession.draft(original).text).toBe("Unsent thread input");
    expect(store.notice()).toContain("Fixture main-chat selection refused");
    expect(store.selectionAction()).toBe(null);
    store.tick();
    expect(native.calls.filter(call => call.name === "select").length).toBe(1);

    const retry = store.select("owner");
    expect(native.calls.filter(call => call.name === "select")).toEqual([
      { name: "select", payload: { botId: "owner" } }, { name: "select", payload: { botId: "owner" } },
    ]);
    native.settle(true); store.tick(); await retry;
    expect(conversation.target()?.threadId).toBe(undefined);
    expect(store.chatSession.draft(original).text).toBe("Unsent thread input");
  } finally { store.close(); }
});

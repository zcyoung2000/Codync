import { expect, test } from "nsh/test";
import { createStore, type NativeSession } from "../../src/app/store";
import { string, type JsonObject } from "../../src/features/contracts";

const target = { botId: "thread-owner", taskId: "work-task", threadId: "work-transcript" };
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

class OwnerSession implements NativeSession {
  generation = 1;
  selecting = false;
  snapshot: JsonObject = { online: true, selectedBot: "previous-bot", selectedThread: null, historyGeneration: "10", bots: [] };
  calls: { name: string; payload: JsonObject }[] = [];
  results: JsonObject = {};
  private sequence = 0;
  private pending?: { id: string; name: string; generation: string };

  poll(): JsonObject {
    return { contract: 1, sessionId: "owner-switch-fixture", closed: false, generation: String(this.generation),
      selecting: this.selecting, commands: { ...this.results }, snapshot: { ...this.snapshot } };
  }

  command(name: string, payload: JsonObject): JsonObject {
    this.calls.push({ name, payload: { ...payload } });
    if (name === "ackCommand") { delete this.results[string(payload.id)]; return { ok: true }; }
    if (this.pending || !["select", "loadThread"].includes(name)) throw new Error("Unexpected fixture command");
    if (name === "loadThread" && (this.selecting || this.snapshot.selectedBot !== target.botId)) throw new Error("Thread dispatched before owner ready");
    this.generation++;
    this.selecting = true;
    const id = String(++this.sequence);
    this.pending = { id, name, generation: String(this.generation) };
    this.results[id] = { pending: true };
    return { ok: true, requestId: id };
  }

  settle(ok = true): void {
    const pending = this.pending;
    if (!pending) throw new Error("No fixture command to settle");
    this.pending = undefined;
    this.results[pending.id] = { pending: false, ok, command: pending.name, generation: pending.generation, context: null,
      ...(ok ? {} : { error: { message: "Fixture selection refused" } }) };
    if (!ok) this.selecting = false;
  }

  ready(thread: typeof target | null): void {
    this.snapshot = { ...this.snapshot, selectedBot: target.botId, selectedThread: thread, historyGeneration: String(this.generation + 10) };
    this.selecting = false;
  }

  async read(): Promise<never> { throw new Error("This fixture must never read a Host"); }
  close(): void {}
}

test("cross-Bot thread opening waits for the owner and exact thread projections after command dispatch", async () => {
  const native = new OwnerSession();
  const store = createStore(native);
  try {
    let finished = false;
    const opening = store.openThread(target).then(value => { finished = true; return value; });
    expect(native.calls).toEqual([{ name: "select", payload: { botId: target.botId } }]);
    expect(store.threadOpenState()?.pending).toBe(true);
    expect(store.online()).toBe(false);
    expect(store.feature.context?.()).toBe(null);
    expect(await store.openThread({ ...target, taskId: "another-task" })).toBe(false);
    await store.select("another-bot");
    expect(native.calls.length).toBe(1);

    native.settle(); store.tick(); await flush();
    expect(finished).toBe(false);
    expect(native.calls.map(call => call.name)).toEqual(["select", "ackCommand"]);
    native.ready(null); store.tick(); await flush();
    expect(native.calls.map(call => call.name)).toEqual(["select", "ackCommand", "loadThread"]);
    expect(native.calls[2].payload).toEqual(target);
    expect(store.online()).toBe(false);
    native.settle(); store.tick(); await flush();
    expect(finished).toBe(false);
    expect(store.threadOpenState()?.pending).toBe(true);
    native.ready(target); store.tick();
    expect(await opening).toBe(true);
    expect(store.threadOpenState()).toBe(null);
    expect(store.online()).toBe(true);
    expect(store.botId()).toBe(target.botId);
    expect(store.snapshot().selectedThread).toEqual(target);
  } finally { store.close(); }
});

test("a refused owner selection retains the requested thread without dispatching its load", async () => {
  const native = new OwnerSession();
  const store = createStore(native);
  try {
    const opening = store.openThread(target);
    native.settle(false); store.tick();
    expect(await opening).toBe(false);
    expect(store.botId()).toBe("previous-bot");
    expect(store.threadOpenState()).toEqual({ target, pending: false, error: "Error: Fixture selection refused" });
    store.tick(); await flush();
    expect(native.calls.map(call => call.name)).toEqual(["select", "ackCommand"]);
  } finally { store.close(); }
});

test("a newer selection generation cancels the remaining hop instead of loading into its owner", async () => {
  const native = new OwnerSession();
  const store = createStore(native);
  try {
    const opening = store.openThread(target);
    native.settle(); store.tick(); await flush();
    native.generation++;
    native.ready(null); store.tick();
    expect(await opening).toBe(false);
    expect(store.threadOpenState()?.target).toEqual(target);
    expect(store.threadOpenState()?.pending).toBe(false);
    expect(native.calls.map(call => call.name)).toEqual(["select", "ackCommand"]);
  } finally { store.close(); }
});

test("thread load failure after owner selection only retries the captured thread on explicit user action", async () => {
  const native = new OwnerSession();
  const store = createStore(native);
  try {
    const opening = store.openThread(target);
    native.settle(); native.ready(null); store.tick(); await flush();
    native.settle(false); store.tick();
    expect(await opening).toBe(false);
    expect(store.threadOpenState()?.target).toEqual(target);
    expect(store.snapshot().selectedThread).toBe(null);
    store.tick(); await flush();
    expect(native.calls.filter(call => call.name === "loadThread").length).toBe(1);

    const retry = store.retryThreadOpen();
    expect(native.calls.filter(call => call.name === "select").length).toBe(1);
    expect(native.calls.filter(call => call.name === "loadThread").map(call => call.payload)).toEqual([target, target]);
    native.settle(); native.ready(target); store.tick();
    expect(await retry).toBe(true);
  } finally { store.close(); }
});

test("a ready flag with a different owner or thread cannot report successful navigation", async () => {
  for (const phase of ["owner", "thread"]) {
    const native = new OwnerSession();
    if (phase === "thread") native.ready(null);
    const store = createStore(native);
    try {
      const opening = store.openThread(target);
      native.settle();
      if (phase === "thread") native.ready({ ...target, taskId: "other-task" });
      else native.selecting = false;
      store.tick();
      expect(await opening).toBe(false);
      expect(store.threadOpenState()?.target).toEqual(target);
      expect(native.calls.filter(call => call.name !== "ackCommand").map(call => call.name)).toEqual([phase === "owner" ? "select" : "loadThread"]);
    } finally { store.close(); }
  }
});

test("offline opening stays local and closing between owner dispatch and readiness prevents thread loading", async () => {
  const native = new OwnerSession();
  native.snapshot.online = false;
  const store = createStore(native);
  try {
    expect(await store.openThread(target)).toBe(false);
    expect(native.calls).toEqual([]);
    native.snapshot.online = true;
    store.tick();
    const retry = store.retryThreadOpen();
    native.settle(); store.tick(); await flush();
    store.close();
    expect(await retry).toBe(false);
    expect(native.calls.filter(call => call.name !== "ackCommand").map(call => call.name)).toEqual(["select"]);
  } finally { store.close(); }
});

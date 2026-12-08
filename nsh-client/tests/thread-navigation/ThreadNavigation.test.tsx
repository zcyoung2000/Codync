import { expect, test } from "nsh/test";
import { createThreadNavigation } from "../../src/app/thread-navigation";
import { createStore, type NativeSession } from "../../src/app/store";
import { string, type JsonObject } from "../../src/features/contracts";

const target = { botId: "bot-original", taskId: "task-original", threadId: "thread-original" };

test("Store retains a failed thread target and retry dispatches that exact target only on user action", async () => {
  class Session implements NativeSession {
    calls: { name: string; payload: JsonObject }[] = [];
    results: JsonObject = {};
    sequence = 0;
    failFirst = true;
    selectedThread: typeof target | null = null;
    poll(): JsonObject {
      return { contract: 1, sessionId: "thread-recovery-fixture", generation: "1", selecting: false, closed: false, commands: this.results,
        snapshot: { online: true, selectedBot: target.botId, selectedThread: this.selectedThread, historyGeneration: "1", bots: [] } };
    }
    command(name: string, payload: JsonObject): JsonObject {
      this.calls.push({ name, payload: { ...payload } });
      if (name === "ackCommand") { delete this.results[string(payload.id)]; return { ok: true }; }
      if (name === "loadThread" && this.failFirst) { this.failFirst = false; return { ok: false, error: { message: "fixture selection timeout" } }; }
      const id = String(++this.sequence);
      this.selectedThread = target;
      this.results[id] = { pending: false, ok: true, command: name, generation: "1", context: null };
      return { ok: true, requestId: id };
    }
    async read(): Promise<JsonObject> { return {}; }
    close(): void {}
  }
  const native = new Session();
  const store = createStore(native);
  try {
    expect(await store.openThread(target)).toBe(false);
    expect(native.calls).toEqual([{ name: "loadThread", payload: target }]);
    expect(store.threadOpenState()).toEqual({ target, pending: false, error: "Error: fixture selection timeout" });

    expect(await store.retryThreadOpen()).toBe(true);
    expect(native.calls.filter(call => call.name === "loadThread")).toEqual([{ name: "loadThread", payload: target }, { name: "loadThread", payload: target }]);
    expect(store.threadOpenState()).toBe(null);
  } finally { store.close(); }
}, 30_000);

test("a pending thread switch blocks a second target until it settles", async () => {
  let resolve: (() => void) | undefined;
  let calls = 0;
  const navigation = createThreadNavigation(async () => {
    calls++;
    return new Promise<void>(done => { resolve = done; });
  });
  const pending = navigation.open(target);

  expect(navigation.state()?.pending).toBe(true);
  expect(await navigation.open({ ...target, taskId: "other-task", threadId: "other-thread" })).toBe(false);
  expect(calls).toBe(1);
  resolve?.();
  expect(await pending).toBe(true);
  expect(navigation.state()).toBe(null);
}, 30_000);

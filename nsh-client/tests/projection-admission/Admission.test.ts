import { computed } from "nsh";
import { expect, test } from "nsh/test";
import { createStore, type NativeSession } from "../../src/app/store";
import type { JsonObject } from "../../src/features/contracts";

const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

class ProjectionSession implements NativeSession {
  budget = false;
  generation = "1";
  snapshot: JsonObject = {
    online: true, selectedBot: "bot-a", selectedThread: null, historyGeneration: "10",
    bots: [{ id: "bot-a", name: "Original Bot", config: {} }],
    messages: [{ id: "original-message", botId: "bot-a", kind: "user", seq: 1, text: "Original text", data: {} }],
    threadMessages: [], traceMessages: [], libraryUpdates: [], reactionObservations: [],
    truncated: { bots: false, messages: false, threadMessages: false, traceMessages: false },
  };
  commands: { name: string; payload: JsonObject }[] = [];
  results: JsonObject = {};
  reads = 0;
  budgetAfterCommand = false;

  poll(): JsonObject {
    const snapshot = this.budget ? { ...this.snapshot, bots: null, messages: null, threadMessages: null,
      traceMessages: null, libraryUpdates: null, reactionObservations: null, truncated: { budget: true } } : this.snapshot;
    return { contract: 1, sessionId: "projection-fixture", connected: true, closed: false, selecting: false,
      generation: this.generation, commands: this.results, snapshot };
  }

  command(name: string, payload: JsonObject): JsonObject {
    this.commands.push({ name, payload });
    if (name === "ackCommand") return { ok: true };
    if (name !== "refresh") throw new Error(`Unexpected command: ${name}`);
    this.results = { "1": { ok: true, command: name, generation: this.generation, context: null } };
    if (this.budgetAfterCommand) this.budget = true;
    return { ok: true, requestId: "1" };
  }

  async read(): Promise<never> { this.reads++; throw new Error("No Host read permitted"); }
  close(): void {}
}

test("a budget-omitted projection cannot replace the last roster, transcript or target identity", () => {
  const native = new ProjectionSession();
  const store = createStore(native);
  try {
    const snapshot = store.snapshot();
    const identity = store.identity();
    const enabled = computed(() => store.feature.online() && store.botId() === "bot-a");
    expect(enabled()).toBe(true);
    native.generation = "2";
    native.snapshot = { ...native.snapshot, selectedBot: "bot-b", historyGeneration: "11" };
    native.budget = true;
    store.tick();
    expect(store.snapshot()).toEqual(snapshot);
    expect(store.bots()).toEqual(snapshot.bots);
    expect(store.botId()).toBe("bot-a");
    expect(store.identity()).toBe(identity);
    expect(store.generation()).toBe("1");
    expect(store.online()).toBe(false);
    expect(enabled()).toBe(false);
    expect(store.feature.context?.()).toBe(null);
    expect(store.fault()).toContain("投影超过传输预算");
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("incomplete startup stays unavailable and refuses target actions or reads without native dispatch", async () => {
  const native = new ProjectionSession();
  native.budget = true;
  const store = createStore(native);
  try {
    expect(store.online()).toBe(false);
    expect(store.botId()).toBe(null);
    expect(store.bots()).toEqual([]);
    expect(store.fault()).toContain("该次投影未接收");
    let readError = "";
    try { await store.feature.read("memory", { botId: "bot-a" }); } catch (error) { readError = String(error); }
    expect(readError).toContain("当前目标不可读取");
    expect((await store.feature.mutate("updateBot", { botId: "bot-a", name: "Changed" }, "修改 Bot")).outcome).toBe("notSent");
    await store.select("bot-a");
    expect(native.commands).toEqual([]);
    expect(native.reads).toBe(0);
    native.budget = false;
    store.tick();
    expect(store.online()).toBe(true);
    expect(store.fault()).toBe("");
    expect(store.botId()).toBe("bot-a");
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("terminal command evidence in an omitted projection remains unconsumed and unacknowledged until recovery", async () => {
  const native = new ProjectionSession();
  const store = createStore(native);
  try {
    native.budgetAfterCommand = true;
    let settled = false;
    const refresh = store.refresh().then(() => { settled = true; });
    await flush();
    expect(settled).toBe(false);
    expect(store.connectionAction()).toBe("refresh");
    expect(native.commands.map(command => command.name)).toEqual(["refresh"]);
    expect(store.state().commands).toEqual({});
    expect(store.online()).toBe(false);
    native.budget = false;
    store.tick();
    await refresh;
    expect(settled).toBe(true);
    expect(store.connectionAction()).toBe(null);
    expect(store.online()).toBe(true);
    expect(native.commands).toEqual([{ name: "refresh", payload: {} }, { name: "ackCommand", payload: { id: "1" } }]);
  } finally { store.close(); }
});

test("a complete current projection recovers normally and a genuinely empty roster clears retained rows", async () => {
  const native = new ProjectionSession();
  const store = createStore(native);
  try {
    native.budget = true;
    store.tick();
    native.budgetAfterCommand = false;
    const refresh = store.refresh();
    await flush();
    expect(native.commands.map(command => command.name)).toEqual(["refresh"]);
    expect(store.online()).toBe(false);
    expect(store.bots().length).toBe(1);
    native.generation = "3";
    native.snapshot = { ...native.snapshot, selectedBot: null, historyGeneration: "12", bots: [], messages: [] };
    native.budget = false;
    store.tick();
    await refresh;
    expect(store.fault()).toBe("");
    expect(store.online()).toBe(true);
    expect(store.generation()).toBe("3");
    expect(store.botId()).toBe(null);
    expect(store.bots()).toEqual([]);
    expect(store.snapshot().messages).toEqual([]);
    expect(native.commands.map(command => command.name)).toEqual(["refresh", "ackCommand"]);
  } finally { store.close(); }
});

import { expect, test } from "nsh/test";
import { createStore, type NativeSession } from "../../src/app/store";
import { mutationScope, mutationTarget, readContext, workQueueMethods } from "../../src/app/protocol";
import { createWorkQueue, workQueueContext, workQueueEligible, workQueueGivers } from "../../src/features/chat/work-queue";
import { object, string, type JsonObject } from "../../src/features/contracts";

const copy = <Value>(value: Value): Value => JSON.parse(JSON.stringify(value)) as Value;
const tasks = (): JsonObject[] => [
  { id: "live", title: "Live", status: "working", source: null, seat: true, origin: "bot", startedAt: 10 },
  { id: "first", title: "First", status: "waiting", wait: { kind: "next" }, source: null, seat: false, origin: "bot" },
  { id: "last", title: "Last", status: "waiting", wait: { kind: "behind" }, source: null, seat: false, origin: "bot" },
  { id: "failed", title: "Failed", status: "failed", source: { kind: "routine", id: "routine" }, seat: false, origin: "bot" },
];

class QueueSession implements NativeSession {
  work = tasks();
  selected: string | null = "bot";
  generation = "1";
  outcome = "succeeded";
  commands: JsonObject = {};
  calls: JsonObject[] = [];
  acks: string[] = [];
  switchAfterAdmission = false;
  switchOnPoll = 0;
  pollCount = 0;
  throwAdmission = false;
  forgeGiver = false;
  sequence = 0;
  snapshot(): JsonObject { return { online: true, selectedBot: this.selected, selectedThread: null, historyGeneration: this.generation,
    bots: [{ id: "bot", config: { maxThreads: 1, slowNearLimit: false, work: this.work } },
      { id: "other", config: { work: [{ id: "other-task", status: "working" }] } }] }; }
  poll(): JsonObject {
    if (++this.pollCount === this.switchOnPoll) { this.selected = "other"; this.generation = "2"; }
    return copy({ contract: 1, sessionId: "queue", generation: this.generation, selecting: false, closed: false, commands: this.commands, snapshot: this.snapshot() });
  }
  command(name: string, payload: JsonObject): JsonObject {
    if (name === "ackCommand") { this.acks.push(string(payload.id)); delete this.commands[string(payload.id)]; return { ok: true }; }
    if (name !== "api") throw new Error("No other commands permitted");
    this.calls.push(copy(payload));
    if (this.throwAdmission) throw new Error("Admission transport interrupted");
    const id = String(++this.sequence);
    const body = object(payload.body);
    const target = mutationTarget(body, string(payload.method));
    if (this.forgeGiver) target.insteadOf = "wrong";
    this.commands[id] = { ok: true, kind: "featureAction", command: "api", sessionId: "queue", requestId: id,
      generation: this.generation, context: readContext(this.snapshot(), true), method: payload.method,
      scope: mutationScope(string(payload.method), body), target, outcome: this.outcome, value: {},
      evidence: { kind: "accepted", method: payload.method, scope: mutationScope(string(payload.method), body) }, message: this.outcome };
    if (this.switchAfterAdmission) { this.selected = "other"; this.generation = "2"; }
    return { ok: true, requestId: id };
  }
  async read(): Promise<never> { throw new Error("No Host reads permitted"); }
  close(): void {}
}

test("queue actions retain the Bot scope and exact optional giver target", () => {
  for (const method of workQueueMethods) expect(mutationScope(method, { botId: "bot", taskId: "first" })).toBe('["bot","bot"]');
  expect(mutationTarget({ botId: "bot", taskId: "first", insteadOf: "live" }, "workCutIn")).toEqual({ botId: "bot", taskId: "first", insteadOf: "live" });
  expect(mutationTarget({ botId: "bot", taskId: "first" }, "workCutIn")).toEqual({ botId: "bot", taskId: "first" });
});

test("official waiting order, live stop, usage start and retry source rules stay distinct", () => {
  const native = new QueueSession();
  const context = (id: string) => workQueueContext(native.snapshot(), "bot", id);
  expect(workQueueEligible("stopWork", context("live"))).toBe(true);
  expect(workQueueEligible("stopWork", context("last"))).toBe(true);
  expect(workQueueEligible("stopWork", context("failed"))).toBe(false);
  expect(workQueueEligible("workFirst", context("first"))).toBe(false);
  expect(workQueueEligible("workFirst", context("last"))).toBe(true);
  expect(workQueueEligible("workStartAnyway", context("first"))).toBe(false);
  native.work[1].wait = { kind: "usage" };
  expect(workQueueEligible("workStartAnyway", context("first"))).toBe(true);
  expect(workQueueEligible("workCutIn", context("first"))).toBe(false);
  expect(workQueueEligible("retryWork", context("failed"))).toBe(true);
  native.work[3].source = { kind: "request", id: "peer" };
  expect(workQueueEligible("retryWork", context("failed"))).toBe(false);
});

test("CutIn uses full seats and a same-owner live own Bot-origin giver", () => {
  const native = new QueueSession();
  const context = () => workQueueContext(native.snapshot(), "bot", "first")!;
  expect(workQueueEligible("workCutIn", context(), "live")).toBe(true);
  for (const patch of [{ seat: false }, { origin: "user" }, { source: { kind: "routine" } }, { status: "stopped" }]) {
    native.work = tasks(); Object.assign(native.work[0], patch);
    expect(workQueueGivers(context()).length).toBe(0);
    expect(workQueueEligible("workCutIn", context(), "live")).toBe(false);
  }
  native.work = tasks(); native.work[1].wait = { kind: "after" };
  expect(workQueueEligible("workCutIn", context(), "live")).toBe(false);
  native.work[1].wait = null;
  expect(workQueueEligible("workCutIn", context(), "live")).toBe(true);
  delete native.work[1].wait;
  expect(workQueueEligible("workCutIn", context(), "live")).toBe(false);
});

test("archived, duplicate, missing and truncated owner rows cannot authorize queue actions", () => {
  const native = new QueueSession();
  expect(workQueueContext(native.snapshot(), "bot", "archive-only")).toBe(null);
  expect(workQueueContext({ ...native.snapshot(), truncated: { bots: true } }, "bot", "first")).toBe(null);
  native.work.push(copy(native.work[1]));
  expect(workQueueContext(native.snapshot(), "bot", "first")).toBe(null);
});

test("confirmation captures identity and dispatch checks both the newer row and selection", async () => {
  const native = new QueueSession(); const store = createStore(native); const queue = createWorkQueue(store);
  try {
    const ticket = queue.capture("stopWork", "bot", "live")!;
    native.work[0].status = "done";
    await queue.run("stopWork", ticket, "Stop");
    expect(native.calls.length).toBe(0);
    native.work[0].status = "working";
    native.switchOnPoll = native.pollCount + 3;
    await queue.run("stopWork", ticket, "Stop");
    expect(native.calls.length).toBe(0);
  } finally { queue.close(); store.close(); }
});

test("a post-admission selection change retains the original accepted receipt without new-page notice", async () => {
  const native = new QueueSession(); const store = createStore(native); const queue = createWorkQueue(store);
  try {
    const ticket = queue.capture("workCutIn", "bot", "first")!;
    native.switchAfterAdmission = true;
    await queue.run("workCutIn", ticket, "Cut in", "live");
    expect(native.calls.length).toBe(1);
    expect(object(native.calls[0].body)).toEqual({ botId: "bot", taskId: "first", insteadOf: "live" });
    expect(store.mutationReceipts()[0].outcome).toBe("succeeded");
    expect(store.mutationReceipts()[0].target).toEqual({ botId: "bot", taskId: "first", insteadOf: "live" });
    expect(native.acks).toEqual(["1"]);
    expect(queue.notice()).toBe("");
    expect(store.notice()).toBe("");
    expect(native.work[0].status).toBe("working");
  } finally { queue.close(); store.close(); }
});

test("Unknown and ambiguous admission lock the original Bot across controller remount without ACK or replay", async () => {
  for (const interrupted of [false, true]) {
    const native = new QueueSession(); native.outcome = "unknown"; native.throwAdmission = interrupted;
    const store = createStore(native); const queue = createWorkQueue(store);
    try {
      await queue.run("retryWork", queue.capture("retryWork", "bot", "failed")!, "Retry");
      queue.close(); const next = createWorkQueue(store);
      try {
        expect(next.can("stopWork", "bot", "live")).toBe(false);
        const receipt = await store.feature.mutate("dropWork", { botId: "bot", taskId: "failed" }, "Drop");
        expect(receipt.outcome).toBe("unknown");
        expect(native.calls.length).toBe(1);
        expect(native.acks).toEqual([]);
      } finally { next.close(); }
    } finally { queue.close(); store.close(); }
  }
});

test("a mismatched giver receipt remains Unknown and unacknowledged", async () => {
  const native = new QueueSession(); native.forgeGiver = true;
  const store = createStore(native); const queue = createWorkQueue(store);
  try {
    await queue.run("workCutIn", queue.capture("workCutIn", "bot", "first")!, "Cut in", "live");
    expect(store.mutationReceipts()[0].outcome).toBe("unknown");
    expect(native.acks).toEqual([]);
  } finally { queue.close(); store.close(); }
});

test("stopWork never admits a missing or null taskId as a bulk stop", async () => {
  const native = new QueueSession(); const store = createStore(native);
  try {
    const bodies: JsonObject[] = [{ botId: "bot" }, { botId: "bot", taskId: null }, { botId: "bot", taskId: "" }];
    for (const body of bodies) {
      const receipt = await store.feature.mutate("stopWork", body, "Stop");
      expect(receipt.outcome).toBe("notSent");
    }
    expect(native.calls).toEqual([]);
  } finally { store.close(); }
});

test("all five row actions use their explicit owner with another or no selected chat", async () => {
  for (const selected of ["other", null]) {
    for (const method of workQueueMethods) {
      const native = new QueueSession(); native.selected = selected;
      if (method === "workStartAnyway") native.work[1].wait = { kind: "usage" };
      const store = createStore(native); const queue = createWorkQueue(store);
      try {
        const taskId = method === "stopWork" ? "live" : method === "workFirst" ? "last" : method === "retryWork" ? "failed" : "first";
        const ticket = queue.capture(method, "bot", taskId)!;
        expect(ticket.context.selectedBot).toBe(selected);
        await queue.run(method, ticket, "Queue action", method === "workCutIn" ? "live" : undefined);
        expect(native.calls.length).toBe(1);
        expect(native.calls[0].method).toBe(method);
        expect(native.calls[0].generation).toBe("1");
        expect(object(native.calls[0].body)).toEqual({ botId: "bot", taskId, ...(method === "workCutIn" ? { insteadOf: "live" } : {}) });
        expect(native.selected).toBe(selected);
        expect(store.mutationReceipts()[0].scope).toBe('["bot","bot"]');
        expect(store.mutationReceipts()[0].outcome).toBe("succeeded");
        expect(native.acks).toEqual(["1"]);
      } finally { queue.close(); store.close(); }
    }
  }
});

test("a different selected chat changing before dispatch still fences the original row request", async () => {
  for (const switchAt of [1, 2, 3]) {
    const native = new QueueSession(); native.selected = "other";
    const store = createStore(native); const queue = createWorkQueue(store);
    try {
      const ticket = queue.capture("stopWork", "bot", "live")!;
      native.switchOnPoll = native.pollCount + switchAt;
      await queue.run("stopWork", ticket, "Stop");
      expect(native.calls.length).toBe(0);
      expect(native.acks).toEqual([]);
    } finally { queue.close(); store.close(); }
  }
});

test("cross-owner Unknown locks the target Bot without locking the unrelated selected Bot", async () => {
  const native = new QueueSession(); native.selected = "other"; native.outcome = "unknown";
  const store = createStore(native); const queue = createWorkQueue(store);
  try {
    await queue.run("stopWork", queue.capture("stopWork", "bot", "live")!, "Stop");
    expect(store.mutationReceipts()[0].scope).toBe('["bot","bot"]');
    expect(native.acks).toEqual([]);
    native.outcome = "succeeded";
    const result = await store.feature.mutate("stopWork", { botId: "other", taskId: "other-task" }, "Stop other");
    expect(result.outcome).toBe("succeeded");
    expect(native.calls.length).toBe(2);
    expect(native.acks).toEqual(["2"]);
    queue.close(); const restored = createWorkQueue(store);
    try { expect(restored.can("retryWork", "bot", "failed")).toBe(false); }
    finally { restored.close(); }
    const retained = await store.feature.mutate("stopWork", { botId: "bot", taskId: "live" }, "Stop original");
    expect(retained.outcome).toBe("unknown");
    expect(native.calls.length).toBe(2);
  } finally { queue.close(); store.close(); }
});

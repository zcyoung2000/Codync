import { expect, test } from "nsh/test";
import { createStore, type NativeSession } from "../../src/app/store";
import { mutationScope, mutationTarget, readContext } from "../../src/app/protocol";
import { object, string, type Json, type JsonObject } from "../../src/features/contracts";
import { WorkflowRunsController } from "../../src/features/workflows/runs";
import { deferred, detail, WorkflowFixtureClient } from "./fixture";

class WorkflowReceiptSession implements NativeSession {
  results: JsonObject = {};
  actions = 0;
  acks: string[] = [];
  poll(): JsonObject { return { contract: 1, sessionId: "workflow-receipt-fixture", generation: "1", commands: this.results, snapshot: { online: true, selectedBot: null, selectedThread: null, historyGeneration: "1", bots: [], messages: [] } }; }
  command(name: string, payload: JsonObject): JsonObject {
    if (name === "ackCommand") { this.acks.push(string(payload.id)); return { ok: true }; }
    if (name !== "api") throw new Error("Only feature actions are allowed in this fixture");
    const method = string(payload.method); const body = object(payload.body); const id = String(++this.actions);
    this.results[id] = { ok: true, pending: false, kind: "featureAction", command: "api", method, scope: mutationScope(method, body), target: mutationTarget(body, method), generation: "1", context: readContext(object(this.poll().snapshot), false), outcome: "unknown", message: "Original workflow action is Unknown" };
    return { ok: true, requestId: id };
  }
  async read(): Promise<unknown> { throw new Error("No native reads in this fixture"); }
  close() {}
}

async function ready() {
  const client = new WorkflowFixtureClient(); const model = new WorkflowRunsController(client);
  model.observe("workflow-a", true); await model.refresh(); await model.select("workflow-a-run-30");
  return { client, model };
}

test("production store returns the immutable original target when another workflow intent is blocked by Unknown", async () => {
  const native = new WorkflowReceiptSession(); const store = createStore(native);
  try {
    const body = { runId: "workflow-a-run-30" };
    const pending = store.feature.mutate("stopWorkflowRun", body, "停止工作流"); body.runId = "mutated-after-admission";
    const first = await pending;
    const blocked = await store.feature.mutate("stopWorkflowRun", { runId: "workflow-b-run-30" }, "停止另一个工作流");
    expect(first.target).toEqual({ runId: "workflow-a-run-30" }); expect(blocked.target).toEqual(first.target);
    expect(blocked.method).toBe("stopWorkflowRun"); expect(blocked.id).toBe(first.id);
    expect(native.actions).toBe(1); expect(native.acks).toEqual([]);
    const client = new WorkflowFixtureClient(); client.mutator = async () => blocked;
    const model = new WorkflowRunsController(client); model.observe("workflow-b", true); await model.refresh(); await model.select("workflow-b-run-30");
    await model.act("stopWorkflowRun");
    expect(model.unknown()).toBe(true); expect(model.attempts()[0].result?.id).toBe("");
    expect(model.attempts()[0].unboundReceipt?.target).toEqual({ runId: "workflow-a-run-30" });
    expect(model.attempts()[0].unboundReceipt?.id).toBe(first.id); model.dispose();
  } finally { store.close(); }
}, 30_000);

test("only exact target plus accepted evidence can lock the intended workflow step as accepted", async () => {
  const { client, model } = await ready();
  await model.act("decideWorkflowStep", "workflow-a-run-30-step", true);
  expect(model.attempts()[0].state).toBe("accepted"); expect(model.attempts()[0].result?.target).toEqual({ stepId: "workflow-a-run-30-step" });
  expect(model.canAct("decideWorkflowStep", "workflow-a-run-30-step")).toBe(false); model.dispose();
  const missing = await ready(); missing.client.mutator = async () => ({ id: "missing-proof", method: "stopWorkflowRun", target: { runId: "workflow-a-run-30" }, outcome: "succeeded", message: "HTTP 200 only" });
  await missing.model.act("stopWorkflowRun"); expect(missing.model.unknown()).toBe(true); expect(missing.model.attempts()[0].result?.outcome).toBe("unknown"); missing.model.dispose();
});

test("newer detail reads supersede action preflight without dispatching or overwriting the newer view", async () => {
  const { client, model } = await ready(); const gate = deferred<Json>();
  client.reader = async () => gate.promise; const pending = model.act("stopWorkflowRun");
  client.reader = async () => ({ run: { ...object(detail().run), status: "done" } }); await model.refreshDetail();
  gate.resolve(detail()); await pending;
  expect(client.mutations).toEqual([]); expect(model.detail?.status).toBe("done"); expect(model.attempts()[0].state).toBe("refused"); model.dispose();
});

test("retry keeps exact step identity and Unknown remains blocked after reopening with the tightened receipt seam", async () => {
  const { client, model } = await ready(); await model.select("workflow-a-run-29"); await model.act("retryWorkflowStep", "workflow-a-run-29-step");
  expect(model.attempts()[0].state).toBe("accepted"); expect(client.mutations).toEqual([{ method: "retryWorkflowStep", body: { stepId: "workflow-a-run-29-step" } }]); model.dispose();
  const unknown = await ready(); unknown.client.nextOutcome = "unknown"; await unknown.model.act("stopWorkflowRun"); unknown.model.dispose();
  const reopened = new WorkflowRunsController(unknown.client); reopened.observe("workflow-a", true); await reopened.refresh(); await reopened.select("workflow-a-run-30");
  expect(reopened.unknown()).toBe(true); expect(reopened.attempts()[0].result?.id).toBe("fixture-action-1");
  await reopened.act("decideWorkflowStep", "workflow-a-run-30-step", false); expect(unknown.client.mutations.length).toBe(1); reopened.dispose();
});

import { expect, test } from "nsh/test";
import { createBotVisibility, hiddenBots, rosterIncomplete, visibilityEligible } from "../../src/app/bot-visibility";
import { createStore, type NativeSession } from "../../src/app/store";
import { mutationScope, mutationTarget, readContext } from "../../src/app/protocol";
import { object, string, type JsonObject } from "../../src/features/contracts";

class VisibilitySession implements NativeSession {
  rows: JsonObject[] = [{ id: "a", name: "Alpha", lead: false, config: { hidden: false, plain: false } }, { id: "b", name: "Beta", lead: true, config: { hidden: true, plain: false } }];
  selected = "a";
  generation = 1;
  truncated = false;
  failSelection = false;
  outcome = "succeeded";
  results: JsonObject = {};
  calls: { name: string; body: JsonObject }[] = [];
  sequence = 0;
  snapshot(): JsonObject { return { online: true, selectedBot: this.selected, selectedThread: null, historyGeneration: String(this.generation), bots: this.rows, truncated: { bots: this.truncated } }; }
  poll(): JsonObject { return { contract: 1, sessionId: "visibility", generation: String(this.generation), selecting: false, closed: false, commands: this.results, snapshot: this.snapshot() }; }
  command(name: string, body: JsonObject): JsonObject {
    this.calls.push({ name, body });
    if (name === "ackCommand") { delete this.results[string(body.id)]; return { ok: true }; }
    const id = String(++this.sequence);
    if (name === "select") {
      this.generation++;
      if (!this.failSelection) this.selected = string(body.botId);
      this.results[id] = { command: name, generation: String(this.generation), context: null, ok: !this.failSelection, error: { message: "Selection refused" } };
    } else if (name === "api") {
      const request = object(body.body);
      this.results[id] = { command: name, kind: "featureAction", method: body.method, scope: mutationScope(string(body.method), request),
        target: mutationTarget(request), context: readContext(this.snapshot(), true), generation: String(this.generation), ok: true,
        outcome: this.outcome, message: this.outcome, evidence: { kind: "canonical" } };
    } else throw new Error("Unexpected command");
    return { ok: true, requestId: id };
  }
  async read(): Promise<never> { throw new Error("No Host reads permitted"); }
  close(): void {}
}

test("only an explicit top-level false on a complete non-plain row offers Hide", () => {
  const row = { id: "a", config: { hidden: false, plain: false, lead: false } };
  for (const lead of [true, null, undefined, "false"]) expect(visibilityEligible({ ...row, ...(lead !== undefined ? { lead } : {}) }, true)).toBe(false);
  expect(visibilityEligible({ ...row, lead: false }, true)).toBe(true);
  expect(visibilityEligible({ ...row, lead: false, truncated: true }, true)).toBe(false);
  expect(visibilityEligible({ ...row, lead: false, config: { plain: true } }, true)).toBe(false);
  expect(visibilityEligible({ ...row, lead: false, config: { deleted: true } }, true)).toBe(false);
});

test("restore includes hidden leads and unknown roles but excludes plain boxes and sorts names", () => {
  const rows: JsonObject[] = [{ id: "lead", name: "Beta", lead: true, config: { hidden: true } }, { id: "unknown", name: "Alpha", lead: null, config: { hidden: true } }, { id: "box", config: { hidden: true, plain: true } }];
  expect(hiddenBots(rows).map(row => row.id)).toEqual(["unknown", "lead"]);
  expect(visibilityEligible(rows[0], false)).toBe(true);
  expect(visibilityEligible(rows[1], false)).toBe(true);
});

test("confirmation cancellation or a newly promoted lead never dispatches updateBot", async () => {
  for (const promote of [false, true]) {
    const native = new VisibilitySession(); const store = createStore(native); const visibility = createBotVisibility(store);
    try {
      await visibility.change("a", true, async () => { if (promote) native.rows[0].lead = true; return promote; });
      expect(native.calls).toEqual([]);
      expect(visibility.pending()).toBe(null);
    } finally { visibility.close(); store.close(); }
  }
});

test("Hide uses the confirmed row id and never writes a role or optimistically removes the row", async () => {
  const native = new VisibilitySession(); const store = createStore(native); const visibility = createBotVisibility(store);
  try {
    await visibility.change("a", true, async () => true);
    expect(native.calls.filter(call => call.name === "api").map(call => object(call.body.body))).toEqual([{ id: "a", hidden: true }]);
    expect(object(store.bots()[0].config).hidden).toBe(false);
  } finally { visibility.close(); store.close(); }
});

test("restore selects the original hidden Bot then submits only its exact id and hidden false", async () => {
  const native = new VisibilitySession(); const store = createStore(native); const visibility = createBotVisibility(store);
  try {
    await visibility.change("b", false);
    expect(native.calls.filter(call => call.name === "select").map(call => call.body)).toEqual([{ botId: "b" }]);
    expect(native.calls.filter(call => call.name === "api").map(call => object(call.body.body))).toEqual([{ id: "b", hidden: false }]);
    expect(object(store.bots()[1].config).hidden).toBe(true);
  } finally { visibility.close(); store.close(); }
});

test("failed target selection never restores the currently selected Bot instead", async () => {
  const native = new VisibilitySession(); native.failSelection = true; const store = createStore(native); const visibility = createBotVisibility(store);
  try { await visibility.change("b", false); expect(native.calls.filter(call => call.name === "api")).toEqual([]); }
  finally { visibility.close(); store.close(); }
});

test("Unknown remains locked after a matching poll and controller remount, with no ACK or replay", async () => {
  const native = new VisibilitySession(); native.outcome = "unknown"; const store = createStore(native); const visibility = createBotVisibility(store);
  try {
    await visibility.change("a", true, async () => true);
    native.rows[0].config = { hidden: true, plain: false }; store.tick(); visibility.close();
    const restored = createBotVisibility(store);
    try {
      expect(restored.canChange("a", false)).toBe(false);
      await restored.change("a", false);
      expect(native.calls.filter(call => call.name === "api").length).toBe(1);
      expect(native.calls.filter(call => call.name === "ackCommand")).toEqual([]);
      expect(store.mutationReceipts()[0].outcome).toBe("unknown");
    } finally { restored.close(); }
  } finally { visibility.close(); store.close(); }
});

test("truncation, confirmation-time generation changes and disposal prevent writes", async () => {
  expect(rosterIncomplete({ bots: [], truncated: { bots: true } })).toBe(true);
  expect(rosterIncomplete({ bots: [{ id: "stub", truncated: true }] })).toBe(true);
  for (const scenario of ["truncated", "generation", "disposed"]) {
    const native = new VisibilitySession(); const store = createStore(native); const visibility = createBotVisibility(store);
    try {
      await visibility.change("a", true, async () => {
        if (scenario === "truncated") native.truncated = true;
        if (scenario === "generation") native.generation++;
        if (scenario === "disposed") visibility.close();
        return true;
      });
      expect(native.calls).toEqual([]);
    } finally { visibility.close(); store.close(); }
  }
});

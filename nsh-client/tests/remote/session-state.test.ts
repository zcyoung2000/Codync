import { expect, test } from "nsh/test";
import { createRemoteSessionClient } from "../../src/app/remote-session";
import { RemoteSessionState } from "../../src/app/remote-state";
import type { RemoteAction, RemoteNativePort, RemoteOutcome } from "../../src/features/remote/session-contract";

const originalScope = "11111111-1111-4111-8111-111111111111";
const nextScope = "22222222-2222-4222-8222-222222222222";
const otherScope = "33333333-3333-4333-8333-333333333333";
const receiptId = "44444444-4444-4444-8444-444444444444";
const otherReceiptId = "55555555-5555-4555-8555-555555555555";

function poll(patch: Record<string, unknown> = {}) {
  return { scope: originalScope, revision: 1, locked: false, starting: false, error: null, receipts: [], configured: true, active: true, closed: false, ...patch };
}

function receipt(outcome: RemoteOutcome, action: RemoteAction = "signOut", scope = originalScope, id = receiptId, transition: string | null = null) {
  return { id, scope, action, outcome, nextScope: transition };
}

function completion(outcome: "succeeded" | "failed" | "notSent" | "unknown", transition?: string) {
  return { scope: originalScope, id: receiptId, outcome, message: "synthetic", ...(transition ? { nextScope: transition } : {}) };
}

function deferred<Value>() {
  let resolve!: (value: Value) => void;
  const promise = new Promise<Value>(accept => { resolve = accept; });
  return { promise, resolve };
}

function readyState() {
  const state = new RemoteSessionState();
  state.observe(poll());
  return state;
}

class ScriptedPort implements RemoteNativePort {
  value: unknown = poll();
  polls = 0;
  reads: { method: string; body: unknown }[] = [];
  mutations: { action: string; body: unknown }[] = [];
  acknowledgements: { expectedScope: string; originalScope: string; receiptId: string }[] = [];
  reader: (method: string, body: unknown) => Promise<unknown> = async () => null;
  mutator: () => Promise<unknown> = async () => completion("unknown");
  acknowledger: () => Promise<unknown> = async () => ({ scope: originalScope, value: { acknowledged: true } });
  poll() { this.polls += 1; return this.value; }
  readRemote(method: string, body: unknown) { this.reads.push({ method, body }); return this.reader(method, body); }
  mutateRemote(action: string, body: unknown, _label: string) { this.mutations.push({ action, body }); return this.mutator(); }
  acknowledge(body: { expectedScope: string; originalScope: string; receiptId: string }) { this.acknowledgements.push({ ...body }); return this.acknowledger(); }
}

test("Remote lifecycle separates unobserved, not started, starting, ready, error, sealed Unknown and closed", () => {
  const state = new RemoteSessionState();
  expect(state.snapshot().phase).toBe("unobserved");
  state.observe(poll({ scope: null, revision: 0, configured: false, active: false }));
  expect(state.snapshot().phase).toBe("notStarted");
  state.observe(poll({ scope: null, revision: 0, configured: true, active: false }));
  expect(state.snapshot().phase).toBe("notStarted");
  state.observe(poll({ scope: null, revision: 0, starting: true }));
  expect(state.snapshot().phase).toBe("starting");
  state.observe(poll()); expect(state.snapshot().phase).toBe("ready");
  state.observe(poll({ scope: null, error: "fixed backend diagnostic" }));
  expect(state.snapshot().phase).toBe("failed");
  state.observe(poll({ scope: null, locked: true, receipts: [receipt("unknown")] }));
  expect(state.snapshot().phase).toBe("unknownLocked");
  expect(state.snapshot().receipts[0].scope).toBe(originalScope);
  state.observe(poll({ scope: null, active: false, configured: false, closed: true, receipts: [receipt("unknown")] }));
  expect(state.snapshot().phase).toBe("closed");
  expect(state.snapshot().receipts[0].outcome).toBe("unknown");
});

test("native receipt omission cannot clear Unknown or manufacture a terminal result", () => {
  const state = readyState();
  state.observe(poll({ locked: true, receipts: [receipt("unknown", "cloudRename")] }));
  state.observe(poll({ revision: 2, receipts: [] }));
  expect(state.snapshot().phase).toBe("unknownLocked");
  expect(state.consume(originalScope, receiptId)).toBe(false);
  expect(state.beginAcknowledgement(originalScope, receiptId)).toBe(null);
  expect(state.begin("beginSignIn", originalScope)).toBe(null);
});

test("restored pending receipts block fresh actions and remain distinct from Unknown", () => {
  const state = readyState();
  state.observe(poll({ locked: true, receipts: [receipt("queued", "cloudRename")] }));
  expect(state.snapshot().phase).toBe("pending");
  expect(state.begin("cloudRename", originalScope)).toBe(null);
  state.observe(poll({ revision: 2, receipts: [receipt("succeeded", "cloudRename")] }));
  expect(state.snapshot().phase).toBe("ready");
  expect(state.snapshot().receipts[0].acknowledgement).toBe("retained");
});

test("client construction is inert and invalidates identity before calling the injected mutation", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port);
  expect(port.polls).toBe(0); expect(client.lifecycle().phase).toBe("unobserved");
  client.sync();
  const answer = deferred<unknown>();
  port.mutator = () => {
    expect(client.scope()).toBe(null);
    expect(client.lifecycle().phase).toBe("transitioning");
    return answer.promise;
  };
  const pending = client.mutateRemote("signOut", { expectedScope: originalScope, userId: "synthetic-user" }, "退出");
  expect(client.scope()).toBe(null);
  client.sync(); expect(client.scope()).toBe(null);
  answer.resolve({ scope: originalScope, id: "", outcome: "notSent", message: "refused before dispatch" });
  const result = await pending;
  expect(result.outcome).toBe("notSent"); expect(client.scope()).toBe(originalScope);
  expect(port.mutations.length).toBe(1);
});

test("an old projection is rejected even when an identity refusal restores the same scope", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port);
  client.sync();
  const answer = deferred<unknown>(); port.reader = () => answer.promise;
  const reading = client.readRemote("overview", { expectedScope: originalScope }).then(() => false, () => true);
  port.mutator = async () => ({ scope: originalScope, id: "", outcome: "notSent", message: "refused" });
  await client.mutateRemote("signOut", { expectedScope: originalScope, userId: "synthetic-user" }, "退出");
  answer.resolve({ scope: originalScope, value: { revision: 1 } });
  expect(await reading).toBe(true);
});

test("verified identity terminal retains old scope and permits only consumed terminal ACK using current authority", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port); client.sync();
  port.mutator = async () => {
    port.value = poll({ scope: nextScope, receipts: [receipt("succeeded", "signOut", originalScope, receiptId, nextScope)] });
    return completion("succeeded", nextScope);
  };
  const result = await client.mutateRemote("signOut", { expectedScope: originalScope, userId: "synthetic-user" }, "退出");
  expect(result.scope).toBe(originalScope); expect(result.nextScope).toBe(nextScope);
  expect(client.scope()).toBe(nextScope);
  expect(client.lifecycle().receipts[0].scope).toBe(originalScope);
  expect(await client.acknowledgeReceipt(originalScope, receiptId)).toBe(false);
  expect(port.acknowledgements.length).toBe(0);
  expect(client.consumeReceipt(originalScope, receiptId)).toBe(true);
  port.acknowledger = async () => { port.value = poll({ scope: nextScope, revision: 2 }); return { scope: nextScope, value: { acknowledged: true } }; };
  expect(await client.acknowledgeReceipt(originalScope, receiptId)).toBe(true);
  expect(port.acknowledgements).toEqual([{ expectedScope: nextScope, originalScope, receiptId }]);
  expect(client.lifecycle().receipts.length).toBe(0);
});

test("unconfirmed ACK retains terminal metadata and never resends an action or automatically retries ACK", async () => {
  const port = new ScriptedPort();
  port.value = poll({ receipts: [receipt("failed", "cloudRename")] });
  const client = createRemoteSessionClient(port); client.sync(); client.consumeReceipt(originalScope, receiptId);
  port.acknowledger = async () => ({ scope: otherScope, value: { acknowledged: true } });
  expect(await client.acknowledgeReceipt(originalScope, receiptId)).toBe(false);
  expect(client.lifecycle().receipts[0].acknowledgement).toBe("unconfirmed");
  expect(await client.acknowledgeReceipt(originalScope, receiptId)).toBe(false);
  client.sync();
  expect(port.acknowledgements.length).toBe(1); expect(port.mutations.length).toBe(0);
});

test("transport uncertainty may resolve only through the exact receipt ID, without changing the original outcome", () => {
  const state = readyState();
  const request = state.begin("cloudRename", originalScope);
  if (!request) throw new Error("fixture admission failed");
  const result = state.complete(request, completion("unknown"));
  expect(result.outcome).toBe("unknown");
  state.observe(poll({ receipts: [receipt("succeeded", "cloudRename", originalScope, otherReceiptId)] }));
  expect(state.snapshot().phase).toBe("unknownLocked");
  state.observe(poll({ revision: 2, receipts: [receipt("succeeded", "cloudRename")] }));
  expect(state.snapshot().phase).toBe("ready");
  expect(state.receipt(originalScope, receiptId)?.outcome).toBe("succeeded");
  expect(result.outcome).toBe("unknown");
});

test("loss without a request ID cannot be correlated by scope, action, refreshed rows or the only observed receipt", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port); client.sync();
  port.mutator = async () => { throw new Error("synthetic secret must not enter metadata"); };
  const result = await client.mutateRemote("cloudRename", { expectedScope: originalScope, cloudComputerId: "synthetic-machine", revision: "revision-1", name: "New" }, "改名");
  expect(result.outcome).toBe("unknown");
  port.value = poll({ receipts: [receipt("succeeded", "cloudRename")] }); client.sync();
  expect(client.lifecycle().phase).toBe("unknownLocked");
  expect(client.lifecycle().pending?.id).toBe(null);
  expect(JSON.stringify(client.lifecycle()).includes("synthetic secret")).toBe(false);
  await client.mutateRemote("cloudRename", { expectedScope: originalScope, cloudComputerId: "synthetic-machine", revision: "revision-1", name: "New" }, "改名");
  expect(port.mutations.length).toBe(1);
});

test("old receipt reads use current envelope authority and preserve the original operation scope", async () => {
  const port = new ScriptedPort();
  port.value = poll({ scope: nextScope, receipts: [receipt("succeeded", "signOut", originalScope, receiptId, nextScope)] });
  port.reader = async () => ({ scope: nextScope, value: completion("succeeded", nextScope) });
  const client = createRemoteSessionClient(port); client.sync();
  const result = await client.readRemote("receipt", { expectedScope: nextScope, receiptId });
  expect(result.scope).toBe(nextScope); expect(result.value.scope).toBe(originalScope);
  expect(client.lifecycle().receipts[0].acknowledgement).toBe("retained");
});

test("invalid transition evidence and conflicting canonical outcomes fail closed instead of announcing success", () => {
  const state = readyState();
  const request = state.begin("cloudRename", originalScope);
  if (!request) throw new Error("fixture admission failed");
  expect(state.complete(request, completion("succeeded", nextScope)).outcome).toBe("unknown");
  expect(state.snapshot().phase).toBe("unknownLocked");
  const restored = readyState();
  restored.observe(poll({ receipts: [receipt("unknown", "cloudRename")] }));
  restored.observe(poll({ revision: 2, receipts: [receipt("succeeded", "cloudRename")] }));
  expect(restored.snapshot().scope).toBe(null); expect(restored.snapshot().error !== null).toBe(true);
  expect(restored.consume(originalScope, receiptId)).toBe(false);
});

test("temporary capabilities and submitted secret fields never enter retained state; stop preserves uncertainty", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port); client.sync();
  port.mutator = async () => ({ ...completion("succeeded"), value: { pairingUrl: "synthetic://temporary-capability" } });
  const result = await client.mutateRemote("pairingOffer", { expectedScope: originalScope, computerId: "synthetic-host", revision: "revision-1", shortCode: true }, "配对");
  expect(JSON.stringify(result.value).includes("temporary-capability")).toBe(true);
  expect(JSON.stringify(client.lifecycle()).includes("temporary-capability")).toBe(false);
  client.stop();
  const count = port.polls; client.sync(); expect(port.polls).toBe(count);
  expect(client.lifecycle().phase).toBe("closed");
  expect(client.lifecycle().receipts[0].scope).toBe(originalScope);
});

test("same UUID revision reset during identity admission uses a new local epoch without accepting earlier data", () => {
  const state = readyState();
  state.observe(poll({ revision: 9 }));
  const before = state.snapshot().epoch;
  const request = state.begin("signOut", originalScope);
  if (!request) throw new Error("fixture admission failed");
  state.observe(poll({ revision: 1 }));
  expect(state.snapshot().scope).toBe(null);
  state.complete(request, { scope: originalScope, id: "", outcome: "notSent", message: "refused" });
  state.observe(poll({ revision: 1 }));
  expect(state.snapshot().phase).toBe("ready"); expect(state.snapshot().epoch > before).toBe(true);
  state.observe(poll({ revision: 0 }));
  expect(state.snapshot().phase).toBe("failed");
});

test("a late ACK consumes only its original receipt and cannot replace a newer identity projection", async () => {
  const port = new ScriptedPort();
  port.value = poll({ scope: nextScope, receipts: [receipt("succeeded", "signOut", originalScope, receiptId, nextScope)] });
  const client = createRemoteSessionClient(port); client.sync(); client.consumeReceipt(originalScope, receiptId);
  const answer = deferred<unknown>(); port.acknowledger = () => answer.promise;
  const acknowledging = client.acknowledgeReceipt(originalScope, receiptId);
  port.value = poll({ scope: otherScope, revision: 1 }); client.sync();
  answer.resolve({ scope: nextScope, value: { acknowledged: true } });
  expect(await acknowledging).toBe(true);
  expect(client.scope()).toBe(otherScope); expect(client.lifecycle().receipts.length).toBe(0);
});

test("stopping an unresolved identity action keeps its original uncertainty and does not touch the port again", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port); client.sync();
  const answer = deferred<unknown>(); port.mutator = () => answer.promise;
  const pending = client.mutateRemote("signOut", { expectedScope: originalScope, userId: "synthetic-user" }, "退出");
  client.stop(); const count = port.polls;
  answer.resolve(completion("unknown")); await pending;
  expect(client.lifecycle().phase).toBe("closed"); expect(client.scope()).toBe(null);
  expect(client.lifecycle().pending?.unknown).toBe(true);
  expect(client.lifecycle().receipts[0].scope).toBe(originalScope);
  expect(port.polls).toBe(count); expect(port.mutations.length).toBe(1);
});

test("binding the same port again cannot discard an anonymous Unknown or reopen a stopped adapter", async () => {
  const port = new ScriptedPort();
  const client = createRemoteSessionClient(port); client.sync();
  port.mutator = async () => { throw new Error("synthetic connection loss"); };
  await client.mutateRemote("signOut", { expectedScope: originalScope, userId: "synthetic-user" }, "退出");
  const rebound = createRemoteSessionClient(port);
  expect(rebound === client).toBe(true);
  expect(rebound.lifecycle().phase).toBe("unknownLocked");
  client.stop();
  expect(createRemoteSessionClient(port).lifecycle().phase).toBe("closed");
  expect(port.mutations.length).toBe(1);
});

test("published lifecycle snapshots cannot be edited to consume or unlock an Unknown receipt", () => {
  const port = new ScriptedPort(); port.value = poll({ locked: true, receipts: [receipt("unknown", "cloudRename")] });
  const client = createRemoteSessionClient(port); client.sync();
  const published = client.lifecycle();
  published.receipts[0].outcome = "succeeded";
  published.receipts[0].acknowledgement = "consumed";
  published.scope = nextScope;
  expect(client.scope()).toBe(originalScope);
  expect(client.lifecycle().phase).toBe("unknownLocked");
  expect(client.consumeReceipt(originalScope, receiptId)).toBe(false);
});

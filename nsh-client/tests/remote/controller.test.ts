import { expect, test } from "nsh/test";
import { RemoteController } from "../../src/features/remote/controller";
import type { RemoteResult } from "../../src/features/remote/contract";
import { deferred, FixtureClient, overview } from "./fixtures";

async function ready() {
  const client = new FixtureClient();
  const model = new RemoteController(client);
  await model.refresh();
  return { client, model };
}

test("signed-out local scope can begin authentication without a Bot or online Host", async () => {
  const { client, model } = await ready();
  client.value.account.phase = "signedOut"; client.value.account.user = null; client.value.managed[0].online = false;
  await model.refresh();
  await model.submit(model.intent("beginSignIn", { provider: "github" }, "登录"));
  expect(client.mutations).toEqual([{ action: "beginSignIn", body: { provider: "github", expectedScope: "scope-1" } }]);
  client.scopeValue = null; model.observe();
  expect(model.intent("beginSignIn", { provider: "google" }, "登录")).toBe(null);
  model.dispose();
});

test("scope invalidation clears previews and display capabilities immediately and rejects a late read", async () => {
  const { client, model } = await ready();
  const answer = deferred<unknown>(); client.reader = () => answer.promise;
  const pending = model.refresh();
  model.offer = { computerId: "fixture-mac", pairingUrl: "fixture://one-use", shortCode: "fixture-code", expiresAt: 4102444800000 };
  client.scopeValue = "scope-2"; model.observe();
  expect(model.view).toBe(null); expect(model.offer).toBe(null); expect(model.preview).toBe(null);
  answer.resolve({ scope: "scope-1", value: overview() }); await pending;
  expect(model.view).toBe(null);
  model.dispose();
});

test("wrong envelope scope and regressed projection cannot replace the current overview", async () => {
  const { client, model } = await ready();
  client.value.revision = 5; await model.refresh();
  client.reader = async () => ({ scope: "scope-1", value: overview() });
  await model.refresh(); expect(model.view).toBe(null); expect(model.error).toContain("无法读取");
  client.reader = async () => ({ scope: "another-scope", value: { ...overview(), revision: 6 } });
  await model.refresh(); expect(model.view).toBe(null);
  model.dispose();
});

test("confirmation rechecks target revision, capability, fingerprint challenge and request expiry", async () => {
  const { client, model } = await ready();
  const trusted = model.intent("sshTrustHostKey", { profileId: "ssh-1", revision: "ssh-r1", challenge: "challenge-1", fingerprints: ["SHA256:fixture-fingerprint"] }, "信任");
  client.value.ssh.status["ssh-1"].challenge = "challenge-2";
  await model.submit(trusted);
  const expired = model.intent("decideAccess", { computerId: "fixture-mac", revision: "mac-1", requestId: "access-1", requestRevision: "access-r1", approve: true }, "批准");
  client.value.managed[0].accessRequests[0].expiresAt = 0;
  await model.submit(expired);
  const destructive = model.intent("cloudDelete", { cloudComputerId: "machine-1", revision: "machine-r1" }, "删除");
  client.value.cloud.machines[0].revision = "machine-r2";
  await model.submit(destructive);
  expect(client.mutations.length).toBe(0);
  model.dispose();
});

test("pending and Unknown block duplicates across remount; only matching terminal receipt unlocks", async () => {
  const { client, model } = await ready();
  const answer = deferred<RemoteResult>(); client.mutator = () => answer.promise;
  const intent = model.intent("cloudSaveKey", { provider: "fixture-provider", key: "synthetic-secret" }, "保存密钥");
  const pending = model.submit(intent);
  await model.submit(intent); expect(client.mutations.length).toBe(1);
  answer.resolve({ scope: "scope-1", id: "receipt-1", outcome: "unknown", message: "" }); await pending;
  expect(JSON.stringify(model.lock())).toContain("cloudSaveKey");
  expect(JSON.stringify(model.lock()).includes("synthetic-secret")).toBe(false);
  model.dispose();
  const reopened = new RemoteController(client); await reopened.refresh();
  expect(reopened.blocked()).toBe(true);
  await reopened.reconcile(); expect(reopened.blocked()).toBe(true);
  client.receipt = { scope: "scope-1", id: "wrong-id", outcome: "succeeded", message: "" };
  await reopened.reconcile(); expect(reopened.blocked()).toBe(true);
  client.receipt = { scope: "scope-1", id: "receipt-1", outcome: "failed", message: "" };
  await reopened.reconcile(); expect(reopened.blocked()).toBe(false);
  expect(client.mutations.length).toBe(1);
  reopened.dispose();
});

test("thrown or malformed mutation replies remain Unknown; notSent is distinguishable without a receipt", async () => {
  const { client, model } = await ready();
  client.mutator = async () => { throw new Error("untrusted service body with synthetic secret"); };
  await model.submit(model.intent("sshConnect", { profileId: "ssh-1", revision: "ssh-r1" }, "连接"));
  expect(client.mutations.length).toBe(0);
  client.value.ssh.status["ssh-1"] = { kind: "idle" };
  await model.submit(model.intent("sshConnect", { profileId: "ssh-1", revision: "ssh-r1" }, "连接"));
  expect(model.lock()?.unknown).toBe(true);
  expect(model.notice.includes("synthetic secret")).toBe(false);
  model.dispose();
  const second = new FixtureClient(); const other = new RemoteController(second); await other.refresh();
  second.mutator = async () => ({ scope: "scope-1", id: "", outcome: "notSent", message: "" });
  await other.submit(other.intent("cloudRename", { cloudComputerId: "machine-1", revision: "machine-r1", name: "New" }, "改名"));
  expect(other.blocked()).toBe(false); expect(other.notice).toContain("未发送");
  other.dispose();
});

test("known terminal receipts use the durable native ACK; Unknown is never acknowledged", async () => {
  const { client, model } = await ready();
  await model.submit(model.intent("cloudRename", { cloudComputerId: "machine-1", revision: "machine-r1", name: "Renamed" }, "改名"));
  expect(client.acknowledgements).toEqual([{ expectedScope: "scope-1", originalScope: "scope-1", receiptId: "receipt-1" }]);
  model.dispose();
  const unknownClient = new FixtureClient();
  const unknownModel = new RemoteController(unknownClient);
  await unknownModel.refresh();
  unknownClient.outcome = "unknown";
  await unknownModel.submit(unknownModel.intent("cloudDelete", { cloudComputerId: "machine-1", revision: "machine-r1" }, "删除"));
  expect(unknownClient.acknowledgements.length).toBe(0);
  expect(unknownModel.blocked()).toBe(true);
  unknownModel.dispose();
});

test("identity-changing successful receipt belongs to old scope and refreshes only its declared next scope", async () => {
  const { client, model } = await ready();
  const answer = deferred<RemoteResult>(); client.mutator = () => answer.promise;
  const pending = model.submit(model.intent("signOut", { userId: "fixture-user" }, "退出"));
  client.scopeValue = "signed-out-scope"; client.value = overview();
  client.value.account.phase = "signedOut"; client.value.account.user = null; model.observe();
  answer.resolve({ scope: "scope-1", nextScope: "signed-out-scope", id: "receipt-1", outcome: "succeeded", message: "old account" });
  const result = await pending;
  expect(result?.scope).toBe("scope-1"); expect(model.scope).toBe("signed-out-scope");
  expect(model.view?.account.user).toBe(null); expect(model.notice).toBe("");
  model.dispose();
});

test("preview reads never mutate and expired or mismatched preview is not displayed", async () => {
  const { client, model } = await ready();
  await model.readDetail("leavePreview", { computerId: "fixture-mac", revision: "mac-1" });
  expect(model.preview?.names).toEqual(["Fixture Phone"]); expect(client.mutations.length).toBe(0);
  client.reader = async () => ({ scope: "scope-1", value: { token: "expired", computerId: "fixture-mac", computerRevision: "mac-1", userId: "fixture-user", names: [], namesKnown: true, expiresAt: 0 } });
  await model.readDetail("leavePreview", { computerId: "fixture-mac", revision: "mac-1" });
  expect(model.preview).toBe(null); expect(model.detailError).toContain("预览");
  model.dispose();
});

test("callbacks require current attempt and exact application scheme; cancel defeats a late callback", async () => {
  const { client, model } = await ready();
  client.value.account.phase = "waitingForBrowser"; client.value.account.attempt = "attempt-1";
  await model.receiveCallback("codync-nsh-fixture://elsewhere?rotating_token_nonce=fixture");
  expect(client.mutations.length).toBe(0);
  await model.receiveCallback("codync-nsh-fixture://callback?rotating_token_nonce=fixture");
  expect(client.mutations[0].action).toBe("finishSignIn");
  client.value.account.attempt = null; client.value.account.phase = "signedOut";
  await model.receiveCallback("codync-nsh-fixture://callback?rotating_token_nonce=fixture");
  expect(client.mutations.length).toBe(1);
  model.dispose();
});

test("expired pairing capability disappears without issuing a replacement or persisting the link", async () => {
  const { client, model } = await ready();
  model.offer = { computerId: "fixture-mac", pairingUrl: "fixture://one-use", shortCode: "fixture-code", expiresAt: 10 };
  model.expire(10);
  expect(model.offer).toBe(null); expect(client.mutations.length).toBe(0);
  model.dispose();
});

test("a pairing result arriving after hiding or changing the display target never reopens the secret", async () => {
  const { client, model } = await ready();
  const answer = deferred<RemoteResult>(); client.mutator = () => answer.promise;
  const pending = model.submit(model.intent("pairingOffer", { computerId: "fixture-mac", revision: "mac-1", shortCode: true }, "配对"));
  model.hideOffer();
  answer.resolve({ scope: "scope-1", id: "receipt-1", outcome: "succeeded", message: "", value: { computerId: "fixture-mac", pairingUrl: "fixture://one-use", shortCode: "fixture-code", expiresAt: 4102444800000 } });
  await pending;
  expect(model.offer).toBe(null);
  model.dispose();
});

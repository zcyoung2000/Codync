import { expect, open, test } from "nsh/test";
import { createStore } from "../../src/app/store";
import { canonicalConnectorEdit, connectorSourceEdit } from "../../src/features/extensions/source";
import { ExtensionActions } from "../../src/features/extensions/actions";
import { CapabilityFixture, deferred } from "./fixture";

const screenshotRoot = "/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/";
const draft = { name: "Local notes", description: "Custom command connector", source: "node notes.js", args: "", patch: "" };

test("source edit keeps unread values absent and uses explicit null and empty arrays", () => {
  const native = new CapabilityFixture();
  expect(connectorSourceEdit(native.connectors[0], { ...draft, args: "[]", patch: '{"ACCESS_TOKEN":null,"EMPTY":""}' })).toEqual({ id: "local", args: [], env: { ACCESS_TOKEN: null, EMPTY: "" } });
  expect(connectorSourceEdit(native.connectors[0], { ...draft, args: "null" })).toEqual({ id: "local", args: null });
  expect(() => connectorSourceEdit(native.connectors[0], draft)).toThrow();
  expect(() => connectorSourceEdit({ ...native.connectors[0], registryName: "managed" }, { ...draft, name: "edited" })).toThrow();
  expect(() => connectorSourceEdit(native.connectors[0], { ...draft, args: "[1]" })).toThrow();
  const remote = { name: "Remote search", description: "Custom remote connector", source: "https://new.example.invalid/mcp", args: "", patch: "" };
  expect(() => connectorSourceEdit(native.connectors[1], remote)).toThrow();
  expect(connectorSourceEdit(native.connectors[1], { ...remote, patch: "{}" })).toEqual({ id: "remote", url: remote.source, headers: {} });
  expect(() => connectorSourceEdit(native.connectors[1], { ...remote, patch: '{"Accept":"a","ACCEPT":"b"}' })).toThrow();
  expect(() => connectorSourceEdit(native.connectors[1], { ...remote, patch: '{"Authorization":"manual"}' })).toThrow();
  expect(connectorSourceEdit({ ...native.connectors[1], auth: "none", canSignIn: true }, { ...remote, patch: '{"Authorization":"manual"}' })).toEqual({ id: "remote", url: remote.source, headers: { Authorization: "manual" } });
});

test("installed extensions summary reads and groups host Connectors and Skills", async () => {
  const app = await open("./App.tsx", { width: 800, height: 650, platform: "macos", colorScheme: "light" });
  await app.setViewport(800, 650);
  await app.press("text:Connectors");
  await app.press("label:已安装");
  await app.waitFor("text:Release notes", { timeout: 30_000 });
  expect(app.texts()).toContain("Local notes");
  expect(app.texts()).toContain("Remote search");
  expect(app.texts()).toContain("Skills");
}, 60_000);

test("actual store ACKs only the exact canonical Connector edit and never exposes written values", async () => {
  const native = new CapabilityFixture(); const store = createStore(native);
  const result = await store.feature.mutate("updateConnector", { id: "local", name: "Edited", env: { ACCESS_TOKEN: "fixture-write-only" } }, "Save config");
  expect(result.outcome).toBe("succeeded"); expect(native.acks.length).toBe(1);
  expect(canonicalConnectorEdit(result.value, result.evidence, "local")).toBe(true);
  expect(JSON.stringify(store.mutationReceipts()).includes("fixture-write-only")).toBe(false);
  store.close();
  for (const wrongOwner of [false, true]) {
    const fixture = new CapabilityFixture(); fixture.badOwner = wrongOwner; fixture.outcome = wrongOwner ? "succeeded" : "unknown";
    const current = createStore(fixture);
    expect((await current.feature.mutate("updateConnector", { id: "remote", headers: {} }, "Save config")).outcome).toBe("unknown");
    expect(fixture.acks.length).toBe(0);
    await current.feature.mutate("removeConnector", { id: "local" }, "Remove"); expect(fixture.calls.length).toBe(1);
    current.close();
  }
});

test("OAuth consumes its one-shot once, retains no URL or code and ACKs the consumed terminal", async () => {
  const native = new CapabilityFixture(); const store = createStore(native); let consumed = 0;
  const result = await store.feature.connectorOauth!("remote", value => { consumed++; expect(value.code).toBe("FIXTURE-CODE"); return true; });
  expect(result.outcome).toBe("succeeded"); expect(result.evidence).toEqual({ kind: "accepted" });
  expect(consumed).toBe(1); expect(native.acks.length).toBe(1);
  expect(native.calls[0]).toEqual({ method: "connectorSignIn", body: { generation: "1", id: "remote", showsCode: true } });
  expect(JSON.stringify(store.mutationReceipts()).includes("fixture-state")).toBe(false);
  expect(JSON.stringify(result).includes("FIXTURE-CODE")).toBe(false);
  store.close();
});

test("global Connector edit and OAuth need no selected Bot and known refusal consumes no sensitive value", async () => {
  const native = new CapabilityFixture(); native.selectedBot = null;
  const store = createStore(native);
  expect((await store.feature.mutate("updateConnector", { id: "local", name: "Edited without Bot" }, "Save")).outcome).toBe("succeeded");
  native.outcome = "failed";
  let consumed = 0;
  expect((await store.feature.connectorOauth!("remote", () => { consumed++; return true; })).outcome).toBe("failed");
  expect(consumed).toBe(0); expect(native.acks.length).toBe(2);
  store.close();
});

test("OAuth consumer loss and generation changes remain Unknown without ACK or replay", async () => {
  for (const stale of [false, true]) {
    const native = new CapabilityFixture(); const gate = deferred(); native.gate = gate.promise;
    const store = createStore(native); let consumed = 0;
    const pending = store.feature.connectorOauth!("remote", () => { consumed++; return false; });
    if (stale) { native.generation = "2"; store.tick(); }
    gate.resolve();
    expect((await pending).outcome).toBe("unknown"); expect(native.acks.length).toBe(0); expect(consumed).toBe(stale ? 0 : 1);
    await store.feature.connectorOauth!("remote", () => true); expect(native.calls.length).toBe(1);
    store.close();
  }
});

test("refused terminal ACK does not release Connector or OAuth operation locks", async () => {
  for (const oauth of [false, true]) {
    const native = new CapabilityFixture(); native.rejectAck = true; const store = createStore(native);
    const result = oauth ? await store.feature.connectorOauth!("remote", () => true) : await store.feature.mutate("updateConnector", { id: "local", name: "Edited" }, "Save config");
    expect(result.outcome).toBe("unknown"); expect(native.acks.length).toBe(0);
    await store.feature.mutate("removeConnector", { id: "remote" }, "Remove"); expect(native.calls.length).toBe(1);
    store.close();
  }
});

test("extension pending and Unknown survive feature remount and never become a successful save", async () => {
  const native = new CapabilityFixture(); native.outcome = "unknown";
  const store = createStore(native); const first = new ExtensionActions(store.feature, () => {});
  expect(await first.edit({ id: "local", name: "Edited" })).toBe(false); first.dispose();
  const reopened = new ExtensionActions(store.feature, () => {});
  expect(reopened.state().state).toBe("unknown"); expect(reopened.blocked()).toBe(true);
  expect(await reopened.edit({ id: "local", name: "Another" })).toBe(false); expect(native.calls.length).toBe(1);
  reopened.dispose(); store.close();
});

test("webhook first reads actual saved eligibility, retains no credentials and uses no command ACK", async () => {
  const native = new CapabilityFixture(); const store = createStore(native); let consumed = 0;
  const result = await store.feature.routineWebhook!({ botId: "owner", id: "hook", rotate: false }, value => { consumed++; expect(value.key).toBe("fixture-hook-key"); return true; });
  expect(result.outcome).toBe("succeeded"); expect(consumed).toBe(1); expect(native.reads).toEqual(["routines"]);
  expect(native.calls[0]).toEqual({ method: "routineWebhook", body: { generation: "1", botId: "owner", id: "hook", rotate: false } });
  expect(native.acks.length).toBe(0); expect(JSON.stringify(store.mutationReceipts()).includes("fixture-hook-key")).toBe(false);
  store.close();
});

test("unsaved, non-webhook, changed selection and thread contexts cannot dispatch webhook access", async () => {
  for (const scenario of ["missing", "schedule", "selection", "thread"]) {
    const native = new CapabilityFixture();
    if (scenario === "missing") native.routines = [];
    if (scenario === "schedule") native.routines[0].triggers = [{ type: "cron" }];
    if (scenario === "selection") native.onRead = () => { native.historyGeneration = "8"; };
    if (scenario === "thread") native.selectedThread = { threadId: "child" };
    const store = createStore(native);
    expect((await store.feature.routineWebhook!({ botId: "owner", id: "hook", rotate: true }, () => true)).outcome).toBe("notSent");
    expect(native.calls.length).toBe(0); store.close();
  }
});

test("webhook wrong owner, lost consumer and late selection discard keys and block further rotation", async () => {
  for (const scenario of ["owner", "consumer", "selection"]) {
    const native = new CapabilityFixture(); native.badOwner = scenario === "owner";
    const store = createStore(native); const gate = deferred(); native.gate = gate.promise;
    const dispatched = deferred(); native.onDispatch = dispatched.resolve;
    const pending = store.feature.routineWebhook!({ botId: "owner", id: "hook", rotate: true }, () => false);
    await dispatched.promise;
    if (scenario === "selection") { native.historyGeneration = "8"; store.tick(); }
    gate.resolve();
    expect((await pending).outcome).toBe("unknown");
    await store.feature.routineWebhook!({ botId: "owner", id: "hook", rotate: true }, () => true);
    expect(native.calls.length).toBe(1); expect(native.acks.length).toBe(0); store.close();
  }
});

test("actual Connector source editor and accepted OAuth have distinct readable product states", async () => {
  const app = await open("./App.tsx", { width: 1100, height: 800, platform: "macos", colorScheme: "light" });
  await app.setViewport(1100, 800); await app.press("text:Connectors");
  await app.press("id:connector-edit-local"); await app.clear("id:connector-source-name"); await app.type("id:connector-source-name", "Local edited");
  await app.screenshot(`${screenshotRoot}connector-source-editor.png`);
  await app.press("id:connector-source-save");
  await app.waitFor("text:Host 已确认保存原 Connector 配置；不代表已登录。", { timeout: 30_000 });
  await app.press("id:connector-login-remote"); await app.press("id:connector-oauth-start");
  await app.waitFor("id:connector-oauth-code", { timeout: 30_000 });
  expect(app.value("id:connector-oauth-code")).toBe("FIXTURE-CODE");
  expect(app.texts()).toContain("Host 当前投影：尚未登录");
  await app.screenshot(`${screenshotRoot}connector-oauth-accepted.png`);
  await app.press("label:关闭登录窗口");
  expect(app.count("id:connector-oauth-code")).toBe(0);
}, 60_000);

test("actual Webhook panel reads, reveals and explicitly rotates without leaking into retained state", async () => {
  const app = await open("./App.tsx", { width: 800, height: 650, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 650); await app.press("label:Routines 页面"); await app.press("id:routine-webhook-hook");
  await app.press("id:routine-webhook-read"); await app.waitFor("id:routine-webhook-key", { timeout: 30_000 });
  expect(app.value("id:routine-webhook-key")).toBe("••••••••••••••••");
  await app.screenshot(`${screenshotRoot}routine-webhook-dark.png`);
  await app.press("id:routine-webhook-reveal"); expect(app.value("id:routine-webhook-key")).toBe("fixture-hook-key");
  app.onDialog(() => "替换密钥"); await app.press("id:routine-webhook-rotate");
  await app.waitFor("text:原 Routine 的新密钥已交付。", { timeout: 30_000 });
  await app.press("id:routine-webhook-reveal"); expect(app.value("id:routine-webhook-key")).toBe("fixture-rotated-key");
  expect(app.texts().some(text => text.startsWith("proof:") && text.includes('"leaked":false'))).toBe(true);
  await app.press("label:关闭 Webhook"); expect(app.count("id:routine-webhook-key")).toBe(0);
}, 60_000);

test("sensitive UI source patch is scrollable and Unknown locks other extension operations across remount", async () => {
  const app = await open("./App.tsx", { width: 800, height: 650, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 650); await app.press("text:Connectors");
  await app.press("id:connector-edit-local");
  await app.scroll("id:connector-source-fields", 700);
  await app.press("label:编辑配置变更");
  await app.scroll("id:connector-source-fields", 700);
  await app.type("id:connector-source-patch", JSON.stringify({ EXAMPLE_LABEL: "sample" }));
  expect(app.enabled("id:connector-source-save")).toBe(true);
  await app.screenshot(`${screenshotRoot}connector-source-patch-dark.png`);
  await app.press("label:隐藏配置变更");
  expect(app.count("id:connector-source-patch")).toBe(0);
  await app.press("label:关闭");
  await app.press("label:下次结果未知");
  await app.press("id:connector-login-remote"); await app.press("id:connector-oauth-start");
  await app.waitFor("text:原登录请求结果未知；未自动重新登录。", { timeout: 30_000 });
  expect(app.count("id:connector-oauth-code")).toBe(0);
  expect(app.enabled("id:connector-oauth-start")).toBe(false);
  await app.press("label:关闭登录窗口");
  await app.press("label:重挂载页面"); await app.press("label:重挂载页面"); await app.press("text:Connectors");
  expect(app.enabled("label:添加 Connector…")).toBe(false);
  expect(app.enabled("label:导入配置…")).toBe(false);
  expect(app.enabled("id:connector-edit-local")).toBe(false);
  expect(app.enabled("id:connector-login-remote")).toBe(false);
  await app.screenshot(`${screenshotRoot}connector-oauth-unknown-dark.png`);
  expect(app.texts().some(text => text.startsWith("proof:") && text.includes('"acks":0') && text.includes('"leaked":false'))).toBe(true);
}, 60_000);

test("sensitive UI webhook Unknown clears old credentials and stays blocked after closing and reopening", async () => {
  const app = await open("./App.tsx", { width: 800, height: 650, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 650); await app.press("label:Routines 页面"); await app.press("id:routine-webhook-hook");
  await app.press("id:routine-webhook-read"); await app.waitFor("id:routine-webhook-key", { timeout: 30_000 });
  await app.press("label:关闭 Webhook"); await app.press("label:下次结果未知");
  await app.press("id:routine-webhook-hook"); await app.press("id:routine-webhook-read");
  await app.waitFor("text:原 Webhook 结果未知；未自动重复操作。", { timeout: 30_000 });
  expect(app.count("id:routine-webhook-key")).toBe(0);
  expect(app.enabled("id:routine-webhook-read")).toBe(false);
  expect(app.enabled("id:routine-webhook-rotate")).toBe(false);
  await app.press("label:关闭 Webhook"); await app.press("id:routine-webhook-hook");
  expect(app.enabled("id:routine-webhook-read")).toBe(false);
  expect(app.enabled("id:routine-webhook-rotate")).toBe(false);
  await app.screenshot(`${screenshotRoot}routine-webhook-unknown-dark.png`);
  expect(app.texts().some(text => text.startsWith("proof:") && text.includes('"acks":0') && text.includes('"leaked":false'))).toBe(true);
}, 60_000);

import { expect, open, test } from "nsh/test";
import { createStore } from "../../src/app/store";
import { object, type FeatureClient, type Json, type JsonObject, type MutationResult } from "../../src/features/contracts";
import { ConnectorInstaller, connectorPairs, customConnectorRequest, importConnectorRequest, type ConnectorRequest } from "../../src/features/extensions/connectors";
import { ConnectorFixtureSession, deferred, IMPORT_CONFIG, savedValue } from "./fixture";

function client(mutator?: (method: string, body: JsonObject) => Promise<MutationResult>): FeatureClient {
  return { online: () => true, botId: () => null, botConfig: () => ({}), read: async (): Promise<Json> => ({}), notify: () => {}, mutate: mutator ?? (async () => ({ id: "", outcome: "notSent", message: "unused" })) };
}

function canonical(request: ConnectorRequest, value: JsonObject = savedValue(request)): MutationResult {
  return { id: "original-install", method: request.method, outcome: "succeeded", message: "saved", evidence: { kind: "canonical" }, value };
}

test("connector pairs preserve empty values and delimiters while refusing malformed or duplicate names", () => {
  expect(connectorPairs(" ACCESS_TOKEN=fixture=one:two\r\nEMPTY=\n", "env")).toEqual({ ACCESS_TOKEN: "fixture=one:two", EMPTY: "" });
  expect(connectorPairs("Authorization: Bearer fixture:token\nX-Empty:", "headers")).toEqual({ Authorization: "Bearer fixture:token", "X-Empty": "" });
  for (const [value, kind] of [["broken line", "env"], ["TOKEN=one\nTOKEN=two", "env"], ["AUTH: one\nauth: two", "headers"], ["Bad Name: token", "headers"], ["KEY=one\rhidden", "env"], ["KEY=bad\0value", "env"]] as const) expect(() => connectorPairs(value, kind)).toThrow();
  expect(() => connectorPairs(Array.from({ length: 101 }, (_, index) => `KEY_${index}=x`).join("\n"), "env")).toThrow();
});

test("custom connector variants keep transport-specific credentials separate and enforce native UTF-8 budgets", () => {
  expect(customConnectorRequest(" Notes ", "command", " node notes.js ", "KEY=fixture").body).toEqual({ name: "Notes", command: "node notes.js", url: null, env: { KEY: "fixture" }, headers: {} });
  expect(customConnectorRequest("Search", "url", "https://example.invalid/mcp", "Authorization: Bearer fixture").body).toEqual({ name: "Search", command: null, url: "https://example.invalid/mcp", env: {}, headers: { Authorization: "Bearer fixture" } });
  for (const address of ["http://localhost/mcp", "https://name@example.invalid/mcp", "https://example.invalid/mcp#fragment", "file:///tmp/mcp"]) expect(() => customConnectorRequest("Search", "url", address, "")).toThrow();
  expect(() => customConnectorRequest("界".repeat(67), "command", "node", "")).toThrow();
  expect(() => connectorPairs(`KEY=${"界".repeat(1366)}`, "env")).toThrow();
  expect(() => customConnectorRequest("Large", "command", "node", Array.from({ length: 20 }, (_, index) => `KEY_${index}=${"x".repeat(4000)}`).join("\n"))).toThrow();
});

test("MCP import previews all official wrappers and single entries without rewriting source or exposing values", () => {
  const entry = { command: "node", args: ["notes.js", "two words"], env: { ACCESS_TOKEN: "fixture-private" } };
  for (const wrapper of ["mcpServers", "servers", "context_servers"]) {
    const raw = JSON.stringify({ [wrapper]: { Notes: entry } }, null, 2); const request = importConnectorRequest(raw);
    expect(request.body).toEqual({ config: raw }); expect(request.preview).toEqual([{ name: "Notes", kind: "command", environment: 1, headers: 0 }]);
    expect(JSON.stringify(request.preview).includes("fixture-private")).toBe(false);
  }
  expect(importConnectorRequest(JSON.stringify({ Notes: entry })).preview[0].name).toBe("Notes");
  expect(importConnectorRequest(JSON.stringify(entry)).preview[0].name).toBe("Custom");
  expect(importConnectorRequest(JSON.stringify({ servers: { Local: { httpUrl: "http://127.0.0.1:7123/mcp" } } })).preview[0].kind).toBe("url");
  expect(importConnectorRequest(IMPORT_CONFIG).preview.map(item => item.name)).toEqual(["Notes", "Search"]);
});

test("import preflight refuses invalid JSON, empty maps, ambiguous transport, nonstring arguments and escaped envelope overflow", () => {
  for (const config of ["not JSON", "[]", "{}", '{"servers":{}}', '{"mcpServers":{"Bad":null}}', '{"command":"node","args":[42]}', '{"command":"node","url":"https://example.invalid"}', '{"url":"https://example.invalid","headers":{"X-Key":42}}', '{"servers":{"Remote":{"url":"http://192.168.1.5/mcp"}}}', JSON.stringify({ command: "node", env: { TOKEN: "\n".repeat(15_000) } })]) expect(() => importConnectorRequest(config)).toThrow();
});

test("production store installs globally with no selected Bot and ACKs only the confirmed original command", async () => {
  const native = new ConnectorFixtureSession(); const store = createStore(native); const installer = new ConnectorInstaller(store.feature);
  try {
    const request = customConnectorRequest("Notes", "command", "node notes.js", "TOKEN=fixture");
    const pending = installer.submit(request); request.body.command = "changed-after-admission";
    expect(await pending).toBe(true); expect(installer.state().state).toBe("succeeded");
    expect(native.calls).toEqual([{ method: "installConnector", body: { name: "Notes", command: "node notes.js", url: null, env: { TOKEN: "fixture" }, headers: {} } }]);
    expect(native.acks).toEqual(["1"]); expect(store.botId()).toBe(null);
    await store.feature.read("connectors", {}); expect(native.reads[0].body).toEqual({ generation: "1" });
  } finally { installer.dispose(); store.close(); }
});

test("pending and Unknown installs survive controller remount with no replay or native ACK", async () => {
  const native = new ConnectorFixtureSession(); native.outcome = "unknown"; const store = createStore(native);
  const first = new ConnectorInstaller(store.feature); const request = customConnectorRequest("Notes", "command", "node", "");
  try {
    expect(await first.submit(request)).toBe(false); first.dispose();
    const reopened = new ConnectorInstaller(store.feature);
    expect(reopened.state().state).toBe("unknown"); expect(reopened.state().id).toBe("1"); expect(await reopened.submit(request)).toBe(false);
    expect(native.calls.length).toBe(1); expect(native.acks).toEqual([]); expect(Object.keys(native.results)).toEqual(["1"]);
    reopened.dispose();
  } finally { first.dispose(); store.close(); }
  const held = deferred<MutationResult>(); let calls = 0; const shared = client(async () => { calls++; return held.promise; });
  const pendingController = new ConnectorInstaller(shared); const pending = pendingController.submit(request); pendingController.dispose();
  const remount = new ConnectorInstaller(shared); expect(remount.state().state).toBe("pending"); expect(await remount.submit(request)).toBe(false);
  held.resolve(canonical(request)); expect(await pending).toBe(true); expect(remount.state().state).toBe("succeeded"); expect(calls).toBe(1); remount.dispose();
});

test("accepted, incomplete and unrelated canonical receipts remain Unknown without treating a read as proof", async () => {
  const request = importConnectorRequest(IMPORT_CONFIG);
  for (const result of [canonical(request, { items: [{ id: "partial", name: "Notes" }] }), { ...canonical(request), method: "installConnector" }, { ...canonical(request), evidence: { kind: "accepted" } }, canonical(request, { items: [{ id: "one", name: "Notes" }, { id: "two", name: "Other" }] })]) {
    const installer = new ConnectorInstaller(client(async () => result));
    expect(await installer.submit(request)).toBe(false); expect(installer.state().state).toBe("unknown"); expect(installer.blocked()).toBe(true); installer.dispose();
  }
});

test("explicit failure or notSent can be edited while thrown dispatch and offline stay safe", async () => {
  const request = customConnectorRequest("Notes", "command", "node", "");
  for (const outcome of ["failed", "notSent"] as const) {
    let calls = 0; const installer = new ConnectorInstaller(client(async () => { calls++; return calls === 1 ? { id: "first", outcome, message: "fixture" } : canonical(request); }));
    expect(await installer.submit(request)).toBe(false); expect(installer.state().state).toBe(outcome); expect(await installer.submit(request)).toBe(true); installer.dispose();
  }
  const interrupted = new ConnectorInstaller(client(async () => { throw new Error("fixture interruption"); }));
  expect(await interrupted.submit(request)).toBe(false); expect(interrupted.state().state).toBe("unknown"); interrupted.dispose();
  const offline = client(async () => { throw new Error("should never dispatch"); }); offline.online = () => false;
  const disconnected = new ConnectorInstaller(offline); expect(await disconnected.submit(request)).toBe(false); expect(disconnected.state().state).toBe("idle"); disconnected.dispose();
});

function proof(texts: string[]): JsonObject {
  const raw = texts.find(text => text.startsWith('{"count":'));
  return object(raw ? JSON.parse(raw) : null);
}

test("actual Connector command form explicitly hides environment values and sends them through production store", async () => {
  const app = await open("./App.tsx", { width: 1100, height: 800, colorScheme: "light" });
  await app.press("text:Connectors"); await app.press("label:添加 Connector…");
  expect(app.enabled("id:connector-submit")).toBe(false);
  await app.type("id:connector-name", "Notes"); await app.type("id:connector-command", 'fixture-server --label "two words"');
  await app.press("label:显示配置值");
  await app.type("id:connector-environment", "ACCESS_TOKEN=fixture=one:two\nEMPTY=");
  await app.waitFor("text:待安装 1 项", { timeout: 30_000 });
  expect(app.value("id:connector-environment")).toBe("ACCESS_TOKEN=fixture=one:two\nEMPTY=");
  await app.press("label:隐藏配置值"); expect(app.count("id:connector-environment")).toBe(0);
  expect(app.texts()).toContain("Notes · 命令 · 环境 2 项 / 请求头 0 项");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-command-light.png");
  await app.press("id:connector-submit"); await app.waitFor("text:Host 已确认保存 1 个 Connector；连通性与登录状态尚未验收。", { timeout: 30_000 });
  expect(proof(app.texts())).toEqual({ count: 1, acknowledgements: 1, method: "installConnector", commandExact: true, commandEnvironmentExact: true, urlExact: false, headersExact: false, commandCleared: false, environmentCleared: false, headersCleared: true, importExact: false, readHasBot: false });
}, 60_000);

test("actual URL form rejects duplicate headers then sends only URL credentials in narrow dark", async () => {
  const app = await open("./App.tsx", { width: 800, height: 560, colorScheme: "dark" });
  await app.press("text:Connectors"); await app.press("label:添加 Connector…");
  await app.press("text:HTTPS URL"); await app.type("id:connector-name", "Search"); await app.type("id:connector-url", "https://example.invalid/mcp");
  await app.press("label:显示配置值");
  await app.type("id:connector-headers", "AUTH: one\nauth: two"); expect(app.enabled("id:connector-submit")).toBe(false); expect(proof(app.texts()).count).toBe(0);
  await app.clear("id:connector-headers"); await app.type("id:connector-headers", "Authorization: Bearer fixture:token\nX-Empty:");
  await app.waitFor("text:待安装 1 项", { timeout: 30_000 });
  await app.press("label:隐藏配置值"); expect(app.count("id:connector-headers")).toBe(0);
  await app.setViewport(800, 560);
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-url-dark-narrow.png");
  await app.press("id:connector-submit"); await app.waitFor("text:Host 已确认保存 1 个 Connector；连通性与登录状态尚未验收。", { timeout: 30_000 });
  const result = proof(app.texts()); expect(result.count).toBe(1); expect(result.urlExact).toBe(true); expect(result.headersExact).toBe(true); expect(result.commandCleared).toBe(true); expect(result.environmentCleared).toBe(true);
}, 60_000);

test("actual MCP import previews all entries and passes the original JSON without local IO", async () => {
  const app = await open("./App.tsx", { width: 1100, height: 800, colorScheme: "light" });
  await app.press("text:Connectors"); await app.press("label:导入配置…");
  await app.press("label:显示配置值");
  await app.type("id:connector-config", "not JSON"); expect(app.enabled("id:connector-submit")).toBe(false); expect(proof(app.texts()).count).toBe(0);
  await app.clear("id:connector-config"); await app.type("id:connector-config", IMPORT_CONFIG);
  await app.waitFor("text:待安装 2 项", { timeout: 30_000 });
  expect(app.texts()).toContain("Notes · 命令 · 环境 1 项 / 请求头 0 项"); expect(app.texts()).toContain("Search · URL · 环境 0 项 / 请求头 1 项");
  await app.press("label:隐藏配置值"); expect(app.count("id:connector-config")).toBe(0);
  await app.scroll("id:connector-fields", 400);
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-import-light.png");
  await app.press("id:connector-submit"); await app.waitFor("text:Host 已确认保存 2 个 Connector；连通性与登录状态尚未验收。", { timeout: 30_000 });
  const result = proof(app.texts()); expect(result.count).toBe(1); expect(result.method).toBe("importConnectors"); expect(result.importExact).toBe(true); expect(result.acknowledgements).toBe(1);
}, 60_000);

test("actual Unknown survives page remount, close and refresh without a second install or ACK", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 740, colorScheme: "light" });
  await app.press("label:下次安装 Unknown"); await app.press("text:Connectors"); await app.press("label:添加 Connector…");
  await app.type("id:connector-name", "Notes"); await app.type("id:connector-command", "node notes.js"); await app.press("id:connector-submit");
  await app.waitFor("id:connector-attempt", { timeout: 30_000 }); expect(app.enabled("id:connector-submit")).toBe(false);
  await app.press("label:取消"); await app.press("label:重挂载扩展页"); await app.press("label:重挂载扩展页");
  await app.press("text:Connectors"); await app.press("label:刷新已安装"); await app.press("label:添加 Connector…");
  await app.waitFor("id:connector-attempt", { timeout: 30_000 }); expect(app.enabled("id:connector-submit")).toBe(false);
  expect(app.value("id:connector-name")).toBe(""); expect(app.count("id:connector-environment")).toBe(0);
  expect(proof(app.texts()).count).toBe(1); expect(proof(app.texts()).acknowledgements).toBe(0);
  await app.setViewport(800, 560); await app.setColorScheme("dark");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-unknown-dark-narrow.png");
}, 60_000);

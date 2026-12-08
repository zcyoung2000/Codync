import type { NativeSession } from "../../src/app/store";
import { mutationScope, mutationTarget, readContext } from "../../src/app/protocol";
import { object, string, type JsonObject, type MutationResult } from "../../src/features/contracts";
import { importConnectorRequest, type ConnectorRequest } from "../../src/features/extensions/connectors";

export function deferred<Value>() {
  let resolve!: (value: Value) => void;
  const promise = new Promise<Value>(done => { resolve = done; });
  return { promise, resolve };
}

export function savedValue(request: ConnectorRequest): JsonObject {
  const rows = request.preview.map((item, index) => ({ id: `connector-${index + 1}`, name: item.name, kind: item.kind, auth: null }));
  return request.method === "installConnector" ? { connector: rows[0] } : { items: rows };
}

export class ConnectorFixtureSession implements NativeSession {
  online = true;
  results: JsonObject = {};
  calls: { method: string; body: JsonObject }[] = [];
  reads: { method: string; body: JsonObject }[] = [];
  acks: string[] = [];
  outcome: MutationResult["outcome"] = "succeeded";
  evidence = "canonical";
  installed: JsonObject[] = [];
  private sequence = 0;
  poll(): JsonObject {
    return JSON.parse(JSON.stringify({ contract: 1, sessionId: "connector-fixture", generation: "1", commands: this.results,
      snapshot: { online: this.online, selectedBot: null, selectedThread: null, historyGeneration: "1", bots: [], messages: [] } })) as JsonObject;
  }
  command(name: string, payload: JsonObject): JsonObject {
    if (name === "ackCommand") { this.acks.push(string(payload.id)); delete this.results[string(payload.id)]; return { ok: true }; }
    const method = string(payload.method);
    if (name !== "api" || !["installConnector", "importConnectors"].includes(method)) throw new Error("Unexpected connector fixture command");
    const body = JSON.parse(JSON.stringify(object(payload.body))) as JsonObject;
    this.calls.push({ method, body });
    const id = String(++this.sequence);
    const preview = method === "importConnectors" ? importConnectorRequest(string(body.config)).preview : [{ name: string(body.name), kind: body.url ? "url" as const : "command" as const, environment: 0, headers: 0 }];
    const value = savedValue({ method: method as ConnectorRequest["method"], body, preview });
    if (this.outcome === "succeeded") this.installed.push(...(method === "importConnectors" ? value.items as JsonObject[] : [object(value.connector)]));
    this.results[id] = { ok: true, pending: false, kind: "featureAction", command: "api", method, scope: mutationScope(method, body), target: mutationTarget(body, method), generation: "1", context: readContext(object(this.poll().snapshot), false), outcome: this.outcome, message: this.outcome === "succeeded" ? "Fixture saved" : "Fixture result unknown", value, evidence: { kind: this.evidence } };
    return { ok: true, requestId: id };
  }
  async read(method: string, body: JsonObject): Promise<JsonObject> {
    this.reads.push({ method, body });
    if (!["hello", "connectors"].includes(method)) throw new Error("Unexpected connector fixture read");
    return { ok: true, requestId: String(++this.sequence), sessionId: "connector-fixture", generation: "1", method, request: body, botId: null, context: readContext(object(this.poll().snapshot), false), value: method === "hello" ? { version: "fixture", backends: [] } : { items: this.installed } };
  }
  proof(): JsonObject {
    const last = this.calls[this.calls.length - 1];
    return { count: this.calls.length, acknowledgements: this.acks.length, method: last?.method ?? null,
      commandExact: last?.body.command === 'fixture-server --label "two words"', commandEnvironmentExact: JSON.stringify(last?.body.env) === JSON.stringify({ ACCESS_TOKEN: "fixture=one:two", EMPTY: "" }),
      urlExact: last?.body.url === "https://example.invalid/mcp", headersExact: JSON.stringify(last?.body.headers) === JSON.stringify({ Authorization: "Bearer fixture:token", "X-Empty": "" }),
      commandCleared: last?.body.command === null, environmentCleared: JSON.stringify(last?.body.env) === "{}", headersCleared: JSON.stringify(last?.body.headers) === "{}",
      importExact: last?.body.config === IMPORT_CONFIG, readHasBot: this.reads.some(read => "botId" in read.body) };
  }
  close(): void {}
}

export const IMPORT_CONFIG = JSON.stringify({ mcpServers: { Notes: { command: "node", args: ["notes.js", "two words"], env: { ACCESS_TOKEN: "fixture-import-secret" } }, Search: { url: "https://example.invalid/mcp", headers: { Authorization: "Bearer fixture-import" } } } }, null, 2);

import type { NativeSession } from "../../src/app/store";
import { mutationScope, mutationTarget, readContext } from "../../src/app/protocol";
import { object, string, type JsonObject, type MutationResult } from "../../src/features/contracts";

export function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>(done => { resolve = done; });
  return { promise, resolve };
}

export class CapabilityFixture implements NativeSession {
  generation = "1";
  historyGeneration = "7";
  selectedBot: string | null = "owner";
  selectedThread: JsonObject | null = null;
  online = true;
  commands: JsonObject = {};
  calls: { method: string; body: JsonObject }[] = [];
  reads: string[] = [];
  acks: string[] = [];
  outcome: MutationResult["outcome"] = "succeeded";
  badOwner = false;
  rejectAck = false;
  gate: Promise<void> | null = null;
  onRead: (() => void) | null = null;
  onDispatch: (() => void) | null = null;
  routines: JsonObject[] = [{ id: "hook", botId: "owner", name: "Release events", enabled: true, instruction: "Review incoming release events.", triggers: [{ type: "webhook" }], triggerDescriptions: ["Webhook"] }];
  connectors: JsonObject[] = [
    { id: "local", name: "Local notes", description: "Custom command connector", registryName: null, kind: "local", command: "node notes.js", url: null, keys: ["ACCESS_TOKEN"], auth: "none", canSignIn: false },
    { id: "remote", name: "Remote search", description: "Custom remote connector", registryName: null, kind: "remote", command: null, url: "https://example.invalid/mcp", keys: [], auth: "signedOut", canSignIn: false },
  ];
  private sequence = 0;
  poll(): JsonObject {
    return JSON.parse(JSON.stringify({ contract: 1, sessionId: "capability-fixture", generation: this.generation, commands: this.commands,
      snapshot: { online: this.online, selectedBot: this.selectedBot, selectedThread: this.selectedThread, historyGeneration: this.historyGeneration, bots: [{ id: "owner", name: "Fixture Bot", config: {} }], messages: [] } }));
  }
  private receipt(method: string, body: JsonObject, value: JsonObject, evidence = "canonical"): JsonObject {
    return { ok: true, pending: false, awaitingConsumer: false, kind: "featureAction", command: "api", method, scope: mutationScope(method, body), target: mutationTarget(body, method), sessionId: "capability-fixture", requestId: String(++this.sequence), generation: this.generation, context: readContext(object(this.poll().snapshot), false), outcome: this.outcome, message: "Fixture result", value, evidence: { kind: evidence, method, scope: mutationScope(method, body) } };
  }
  command(name: string, payload: JsonObject): JsonObject {
    if (name === "ackCommand") { if (this.rejectAck) return { ok: false }; this.acks.push(string(payload.id)); delete this.commands[string(payload.id)]; return { ok: true }; }
    if (name !== "api" || payload.method !== "updateConnector") throw new Error("Fixture refuses any unrelated native command");
    const body = object(payload.body); this.calls.push({ method: "updateConnector", body });
    const original = this.connectors.find(row => row.id === body.id)!;
    const connector = { ...original, ...(body.name === undefined ? {} : { name: body.name }), ...(body.command === undefined ? {} : { command: body.command }), ...(body.url === undefined ? {} : { url: body.url }) };
    const result = this.receipt("updateConnector", body, { connector: this.badOwner ? { ...connector, id: "other" } : connector, verify: null });
    if (this.outcome === "succeeded") this.connectors = this.connectors.map(row => row.id === body.id ? connector : row);
    this.commands[string(result.requestId)] = result;
    return { ok: true, requestId: result.requestId };
  }
  async read(method: string, body: JsonObject): Promise<JsonObject> {
    this.reads.push(method);
    const scoped = method === "routines";
    const result: JsonObject = { ok: true, sessionId: "capability-fixture", requestId: String(++this.sequence), generation: this.generation, method, request: body, botId: scoped ? this.selectedBot : null, context: readContext(object(this.poll().snapshot), scoped), value: method === "hello" ? { version: "fixture", backends: [] } : method === "connectors" ? { items: this.connectors } : method === "skills" ? { items: [{ id: "skill-one", name: "Release notes", description: "Summarize releases", source: "fixture" }] } : method === "routines" ? { routines: this.routines, runs: [], followUps: [] } : {} };
    this.onRead?.();
    return JSON.parse(JSON.stringify(result));
  }
  async connectorOauth(method: string, body: JsonObject): Promise<JsonObject> {
    this.calls.push({ method, body });
    const result = this.receipt(method, { id: body.id }, { url: "https://login.example.invalid/authorize?state=fixture-state", code: "FIXTURE-CODE", callback: "host" }, "accepted");
    this.commands[string(result.requestId)] = { ...result, value: null, pending: true, awaitingConsumer: true };
    if (this.gate) await this.gate;
    const { value: discarded, ...retained } = result;
    this.commands[string(result.requestId)] = retained;
    return result;
  }
  async routineWebhook(body: JsonObject): Promise<JsonObject> {
    this.calls.push({ method: "routineWebhook", body });
    this.onDispatch?.();
    const result: JsonObject = { sessionId: "capability-fixture", requestId: String(++this.sequence), generation: this.generation, selectionGeneration: this.historyGeneration, botId: body.botId, routineId: this.badOwner ? "other" : body.id, rotate: body.rotate, outcome: this.outcome, value: { url: null, localUrl: "http://127.0.0.1:15499/hooks/fixture", key: body.rotate ? "fixture-rotated-key" : "fixture-hook-key", needsAccount: true, connected: false } };
    if (this.gate) await this.gate;
    return result;
  }
  close(): void {}
}

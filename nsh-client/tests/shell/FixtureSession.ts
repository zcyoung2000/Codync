import type { NativeSession } from "../../src/app/store";
import { object, string, type JsonObject } from "../../src/features/contracts";
import { readContext } from "../../src/app/protocol";

export class FixtureSession implements NativeSession {
  reads: { method: string; body: JsonObject }[] = [];
  commands: { name: string; payload: JsonObject }[] = [];
  closed = false;
  private sequence = 0;
  private results: JsonObject = {};
  private generation = "1";
  private selectedBot = "fixture-bot-a";
  private selectedThread: JsonObject | null = null;
  private pendingRead?: { resolve: (value: JsonObject) => void; method: string; body: JsonObject };
  hold = false;
  incompleteEmptyRoster = false;
  private bots: JsonObject[] = [
    { id: "fixture-bot-a", name: "Research", backend: "fixture", status: "idle", activity: "等待下一项工作", unread: 2, config: { pinned: true, sharedMemory: true, harnessMemory: null, kind: "agent", section: "工作", work: [{ id: "task-a", thread: "thread-a", title: "Review notes", status: "done" }] } },
    { id: "fixture-bot-b", name: "Writing", backend: "fixture", status: "idle", activity: "准备就绪", unread: 0, config: { sharedMemory: true, harnessMemory: true, kind: "agent", section: "个人", work: [{ id: "task-b", thread: "thread-b", title: "Review notes", status: "done" }] } },
  ];

  poll(): JsonObject {
    return { contract: 1, sessionId: "isolated-shell-fixture", closed: this.closed, connected: true, generation: this.generation, selecting: false, commands: { ...this.results }, snapshot: {
      online: !this.closed, hostStatus: "隔离 UI fixture · 无网络", hostVersion: "fixture", revision: 1, selectedBot: this.selectedBot, selectedThread: this.selectedThread, historyGeneration: this.generation,
      bots: this.incompleteEmptyRoster ? [] : this.bots, truncated: this.incompleteEmptyRoster ? { bots: true } : { bots: false }, messages: [], threadMessages: [], history: { loading: false, exhausted: true, error: "" }, sendReceipts: [], apiReceipts: [], reactions: [],
    } };
  }

  command(name: string, payload: JsonObject): JsonObject {
    this.commands.push({ name, payload });
    if (this.closed) return { ok: false, error: { message: "fixture closed" } };
    if (name === "ackCommand") { delete this.results[string(payload.id)]; return { ok: true, requestId: payload.id ?? null }; }
    if (name === "select") { this.selectedBot = string(payload.botId); this.selectedThread = null; this.generation = String(Number(this.generation) + 1); }
    if (name === "loadThread") this.selectedThread = { botId: payload.botId, taskId: payload.taskId, threadId: payload.threadId };
    const id = String(++this.sequence);
    this.results[id] = { ok: true, pending: false, kind: "fixtureCommand", command: name, generation: this.generation, context: payload.generation === undefined ? null : readContext(object(this.poll().snapshot), true) };
    return { ok: true, requestId: id };
  }

  async read(method: string, body: JsonObject): Promise<JsonObject> {
    this.reads.push({ method, body });
    if (this.hold) return new Promise(resolve => { this.pendingRead = { resolve, method, body }; });
    return this.envelope(method, body);
  }

  release(): void {
    const pending = this.pendingRead;
    this.pendingRead = undefined;
    if (pending) pending.resolve(this.envelope(pending.method, pending.body));
  }

  private envelope(method: string, body: JsonObject): JsonObject {
    const values: Record<string, JsonObject> = { hello: { backends: [] }, connectors: { items: [] }, skills: { items: [] }, credentialLogins: { items: [] }, networkView: { networks: [] }, usage: { providers: [], services: [] }, routines: { routines: [], followUps: [] }, workflows: { workflows: [{ id: "flow-fixture", title: "Welcome flow", enabled: true }] }, workflow: { workflow: { id: "flow-fixture", title: "Welcome flow", source: "script", script: "", revision: 1, enabled: true } }, olderThreads: { threads: [], more: false } };
    return { ok: true, requestId: "1", sessionId: "isolated-shell-fixture", botId: body.botId ?? null, generation: body.generation ?? null, method, context: readContext(object(this.poll().snapshot), body.botId !== undefined), request: body, value: values[method] ?? {} };
  }

  close(): void { this.closed = true; this.release(); }
}

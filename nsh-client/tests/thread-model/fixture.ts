import type { NativeSession } from "../../src/app/store";
import { object, string, type Json, type JsonObject } from "../../src/features/contracts";

export const catalog: JsonObject = {
  models: [
    { id: "balanced", name: "Balanced model", options: [{ id: "effort", name: "推理强度", default: "medium", values: [{ id: "low", name: "Low" }, { id: "high", name: "High" }] }] },
    { id: "focused", name: "Focused model", options: [{ id: "effort", name: "推理强度", default: "medium", values: [{ id: "low", name: "Low" }, { id: "high", name: "High" }] }] },
  ],
  options: [{ id: "wrong", name: "错误的全局选项", values: [] }],
};

const copy = <Value>(value: Value): Value => JSON.parse(JSON.stringify(value)) as Value;

export class ModelFixtureSession implements NativeSession {
  generation = "1";
  task: JsonObject = { id: "task", thread: "thread", title: "验收选中线程的模型设置", talk: true, model: { id: "balanced", options: { retained: "keep" } }, runsOn: "fixture-agent", agent: "fixture-agent", loginProfile: "work-profile" };
  selected: Json = { botId: "owner", taskId: "task", threadId: "thread" };
  results: JsonObject = {};
  calls: JsonObject[] = [];
  reads: { method: string; body: JsonObject }[] = [];
  acks: string[] = [];
  hold = false;
  capability = true;
  outcome = "succeeded";
  forgedModel = false;
  malformedValue = false;
  private sequence = 0;

  poll(): JsonObject {
    return copy({ contract: 1, sessionId: "model-fixture", generation: this.generation, selecting: false, connected: true, closed: false, commands: this.results,
      snapshot: { online: true, selectedBot: "owner", selectedThread: this.selected, historyGeneration: "1",
        bots: [{ id: "owner", name: "Fixture owner", backend: "other-bot-agent", config: { work: [this.task] } }], messages: [], threadMessages: [] } });
  }

  command(name: string, payload: JsonObject): JsonObject {
    if (name === "ackCommand") { this.acks.push(string(payload.id)); delete this.results[string(payload.id)]; return { ok: true }; }
    if (name !== "api") throw new Error("This fixture accepts only feature actions");
    const id = String(++this.sequence);
    const body = copy(object(payload.body));
    this.calls.push(copy(payload));
    this.results[id] = { ok: true, pending: true, command: "api", kind: "featureAction", generation: this.generation,
      method: payload.method ?? null, scope: JSON.stringify(["bot", body.botId]), target: { botId: body.botId ?? null, taskId: body.taskId ?? null, model: body.model ?? null },
      context: { online: true, selectedBot: "owner", selectedThread: copy(this.selected), historyGeneration: "1" } };
    if (!this.hold) this.finish(id);
    return { ok: true, requestId: id };
  }

  finish(id: string): void {
    const result = object(this.results[id]);
    result.pending = false; result.outcome = this.outcome;
    result.message = this.outcome === "unknown" ? "隔离 fixture：原模型请求结果未确认。" : "fixture terminal";
    result.evidence = { kind: "accepted" };
    result.value = this.malformedValue ? { agentChanged: true, loginChanged: false } : { agentChanged: false, loginChanged: false };
    if (this.forgedModel) object(result.target).model = { id: "forged", options: {} };
  }

  async read(method: string, body: JsonObject): Promise<JsonObject> {
    this.reads.push({ method, body: copy(body) });
    return { ok: true, requestId: String(++this.sequence), sessionId: "model-fixture", generation: this.generation,
      method, request: copy(body), botId: null, context: { online: true }, value: method === "hello" ? { threadModel: this.capability, threadAgent: true, backends: [] } : copy(catalog) };
  }

  close(): void {}
}

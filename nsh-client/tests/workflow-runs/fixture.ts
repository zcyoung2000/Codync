import { object, type FeatureClient, type Json, type JsonObject, type MutationResult } from "../../src/features/contracts";

export function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

export function summary(index = 30, workflowId = "workflow-a"): JsonObject {
  return { id: `${workflowId}-run-${index}`, number: index, status: index === 30 ? "approval" : index === 29 ? "failed" : "done", source: "manual", startedAt: 1_796_610_000_000 + index * 1000, endedAt: index < 30 ? 1_796_610_001_000 + index * 1000 : null, error: null };
}

export function detail(index = 30, workflowId = "workflow-a"): JsonObject {
  const run = summary(index, workflowId);
  return { run: { ...run, workflowId, graph: { nodes: [], edges: [], strokes: [] }, output: null,
    steps: [{ id: `${run.id}-step`, nodeId: "review", requestId: `request-${index}`, attempt: 1, kind: "approval", title: index === 29 ? "检查失败" : "人工复核", status: index === 30 ? "approval" : index === 29 ? "failed" : "done", input: "请核对这份报告，再决定下一步。", output: index === 29 ? "" : "Draft prepared for review.", error: index === 29 ? "Fixture: required section missing." : null, truncated: index === 30, passes: 1, startedAt: run.startedAt, endedAt: run.endedAt }],
  } };
}

export class WorkflowFixtureClient implements FeatureClient {
  connected = true;
  reads: { method: string; body: JsonObject }[] = [];
  mutations: { method: string; body: JsonObject }[] = [];
  notices: string[] = [];
  nextOutcome: MutationResult["outcome"] = "succeeded";
  reader: ((method: string, body: JsonObject) => Promise<Json>) | null = null;
  mutator: ((method: string, body: JsonObject) => Promise<MutationResult>) | null = null;
  online() { return this.connected; }
  botId() { return null; }
  botConfig() { return {}; }
  notify(message: string) { this.notices.push(message); }
  workflow(id: string): JsonObject { return { id, title: id === "workflow-a" ? "Review pipeline" : "Other pipeline", enabled: true, revision: 3, source: "graph", graph: { nodes: [], edges: [], strokes: [] } }; }
  async read(method: string, body: JsonObject): Promise<Json> {
    this.reads.push({ method, body });
    if (this.reader) return this.reader(method, body);
    if (method === "workflows") return { workflows: [this.workflow("workflow-a"), this.workflow("workflow-b")] };
    if (method === "workflow") return { workflow: this.workflow(String(body.id)) };
    if (method === "workflowVersions") return { versions: [] };
    if (method === "workflowRuns") {
      const workflowId = String(body.id); const before = object(body.before);
      const first = before.id ? Number(String(before.id).split("-").pop()) - 1 : 30;
      const rows = Array.from({ length: Math.min(first, Number(body.limit)) }, (_, index) => summary(first - index, workflowId));
      return { runs: rows, hasMore: first > Number(body.limit) };
    }
    if (method === "workflowRun") { const id = String(body.runId); return detail(Number(id.split("-").pop()), id.slice(0, id.lastIndexOf("-run-"))); }
    throw new Error(`Unsupported workflow fixture read: ${method}`);
  }
  async mutate(method: string, body: JsonObject): Promise<MutationResult> {
    this.mutations.push({ method, body });
    if (this.mutator) return this.mutator(method, body);
    return { id: `fixture-action-${this.mutations.length}`, method, target: method === "stopWorkflowRun" ? { runId: body.runId ?? null } : { stepId: body.stepId ?? null }, outcome: this.nextOutcome, message: this.nextOutcome === "unknown" ? "隔离 fixture：原操作结果未确认。" : "隔离 fixture：请求已受理。", evidence: { kind: "accepted" }, value: { ok: true } };
  }
}

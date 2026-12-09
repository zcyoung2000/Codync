import { object, string, type FeatureClient, type Json, type JsonObject } from "../../src/features/contracts";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";

export const copy = <Value,>(value: Value): Value => JSON.parse(JSON.stringify(value));

export const authoredGraph: JsonObject = {
  nodes: [
    { id: "cond-a", kind: "condition", at: { x: 0, y: 0 }, locked: false, fields: { op: "contains", value: "ready" } },
    { id: "approval-a", kind: "approval", at: { x: 500, y: 0 }, locked: false, fields: { question: "Approve release" } },
    { id: "output-a", kind: "output", at: { x: 1000, y: 0 }, locked: false, fields: { target: "notify" } },
  ], edges: [], strokes: [],
};

export function authoringClient(changed: (request: JsonObject) => void): FeatureClient {
  const workflows: JsonObject[] = [
    { id: "empty", title: "Empty authoring", graph: { nodes: [], edges: [], strokes: [] } },
    { id: "branches", title: "Conditional authoring", graph: copy(authoredGraph) },
    { id: "legacy", title: "Invalid fields preserved", graph: { nodes: [{ id: "legacy-node", kind: "prompt", at: { x: 0, y: 0 }, fields: { text: "Original content is preserved", title: "Invalid old client field" }, locked: false }], edges: [], strokes: [] } },
    { id: "readonly", title: "Read only source", graph: { nodes: [], edges: [], strokes: [] }, editMode: "readOnly" },
  ].map(row => ({ revision: 7, source: "graph", enabled: true, ...row }) as JsonObject);
  let sequence = 0;
  return {
    online: () => true, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body): Promise<Json> {
      if (method === "workflows") return { workflows: copy(workflows) };
      if (method === "workflow") return { workflow: copy(workflows.find(row => row.id === body.id)!) };
      if (method === "workflowVersions") return { versions: [] };
      throw new Error(`Unrelated authoring fixture read refused: ${method}`);
    },
    async mutate(method, body) {
      if (method !== "saveWorkflowGraph") throw new Error(`Unrelated authoring fixture mutation refused: ${method}`);
      const current = workflows.find(row => row.id === body.id);
      if (!current || current.editMode === "readOnly" || body.baseRevision !== current.revision) throw new Error("Wrong workflow or revision");
      const graph = copy(object(body.graph));
      const problem = validate(graph as unknown as Graph);
      if (problem) throw new Error(`Official desktop validator refused: ${problem.message}`);
      current.graph = graph; current.revision = Number(current.revision) + 1;
      changed({ method, body: copy(body), count: ++sequence, oracle: "official desktop validate accepted; scripted client only" });
      return { id: `authoring-${sequence}`, method, target: { id: string(body.id), baseRevision: body.baseRevision ?? null }, outcome: "succeeded", message: "隔离官方图校验通过；未访问 Host。", evidence: { kind: "canonical" }, value: { ok: true, workflow: copy(current) } };
    },
  };
}

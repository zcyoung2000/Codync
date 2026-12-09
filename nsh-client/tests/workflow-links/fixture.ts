import { object, type FeatureClient, type Json, type JsonObject } from "../../src/features/contracts";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";

export const copy = <Value,>(value: Value): Value => JSON.parse(JSON.stringify(value));
export const linkGraph: JsonObject = {
  nodes: [
    { id: "source", kind: "prompt", at: { x: -120, y: 120 }, size: { width: 240, height: 180 }, fields: { text: "Release input" } },
    { id: "branch", kind: "condition", at: { x: 260, y: 120 }, size: { width: 260, height: 176 }, fields: { op: "contains", value: "ready" } },
    { id: "review", kind: "approval", at: { x: 660, y: 0 }, size: { width: 240, height: 150 }, fields: { question: "Ready to ship?" } },
    { id: "notify", kind: "output", at: { x: 660, y: 300 }, size: { width: 240, height: 150 }, fields: { target: "notify" } },
  ], edges: [], strokes: [],
};

export function linkClient(changed: (request: JsonObject) => void): FeatureClient {
  const rows: JsonObject[] = [
    { id: "links", title: "Release routing" },
    { id: "readonly", title: "Read only routing", editMode: "readOnly" },
    { id: "unknown", title: "Unconfirmed routing" },
  ].map(row => ({ ...row, graph: copy(linkGraph), revision: 31, source: "graph", enabled: true }) as JsonObject);
  let count = 0;
  return {
    online: () => true, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body): Promise<Json> {
      if (method === "workflows") return { workflows: copy(rows) };
      if (method === "workflow") return { workflow: copy(rows.find(row => row.id === body.id)!) };
      if (method === "workflowVersions") return { versions: [] };
      throw new Error(`Unrelated read refused: ${method}`);
    },
    async mutate(method, body) {
      if (method !== "saveWorkflowGraph") throw new Error(`Unrelated action refused: ${method}`);
      const row = rows.find(row => row.id === body.id);
      if (!row || row.editMode === "readOnly" || body.baseRevision !== row.revision) throw new Error("Wrong target or revision");
      const next = copy(object(body.graph));
      const problem = validate(next as unknown as Graph);
      if (problem) throw new Error(`Official graph validator: ${problem.message}`);
      changed({ count: ++count, method, body: copy(body) });
      if (row.id === "unknown") return { id: `links-${count}`, outcome: "unknown", message: "连线保存结果未知，未自动重试。" };
      row.graph = next; row.revision = Number(row.revision) + 1;
      return { id: `links-${count}`, outcome: "succeeded", message: "隔离保存，无真实 Host。", value: { ok: true, workflow: copy(row) } };
    },
  };
}

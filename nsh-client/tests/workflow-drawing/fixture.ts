import { object, string, type FeatureClient, type Json, type JsonObject } from "../../src/features/contracts";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";

export const copy = <Value,>(value: Value): Value => JSON.parse(JSON.stringify(value));
export const emptyInk: JsonObject = { nodes: [], edges: [], strokes: [] };
export const stepInk: JsonObject = { nodes: [{ id: "exec-a", kind: "prompt", at: { x: 0, y: 0 }, fields: { text: "Release note" }, locked: false }], edges: [], strokes: [] };
export const savedInk: JsonObject = {
  nodes: [], edges: [],
  strokes: [
    { id: "saved-pen", brush: "pen", color: "#f97316", width: 3, points: [{ x: -140, y: -50 }, { x: -70, y: -70 }, { x: 0, y: -10 }, { x: 70, y: -40 }, { x: 140, y: -20 }] },
    { id: "saved-marker", brush: "marker", color: "#60a5fa", width: 14, points: [{ x: -100, y: 40 }, { x: 100, y: 40 }] },
  ],
};

export function drawingClient(changed: (request: JsonObject) => void): FeatureClient {
  const workflows: JsonObject[] = [
    { id: "ink", title: "Ink workspace", graph: copy(emptyInk) },
    { id: "step", title: "Draw over execution step", graph: copy(stepInk) },
    { id: "saved", title: "Saved drawings", graph: copy(savedInk), editMode: "readOnly" },
    { id: "unknown", title: "Unconfirmed drawing", graph: copy(savedInk) },
  ].map(row => ({ revision: 12, source: "graph", enabled: true, ...row }) as JsonObject);
  let sequence = 0;
  return {
    online: () => true, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body): Promise<Json> {
      if (method === "workflows") return { workflows: copy(workflows) };
      if (method === "workflow") return { workflow: copy(workflows.find(row => row.id === body.id)!) };
      if (method === "workflowVersions") return { versions: [] };
      throw new Error(`Unrelated drawing fixture read refused: ${method}`);
    },
    async mutate(method, body) {
      if (method !== "saveWorkflowGraph") throw new Error(`Unrelated drawing fixture mutation refused: ${method}`);
      const current = workflows.find(row => row.id === body.id);
      if (!current || current.editMode === "readOnly" || body.baseRevision !== current.revision) throw new Error("Wrong drawing target or revision");
      const graph = copy(object(body.graph));
      const problem = validate(graph as unknown as Graph);
      if (problem) throw new Error(`Official validator refused drawing: ${problem.message}`);
      changed({ method, body: copy(body), count: ++sequence });
      if (body.id === "unknown") return { id: `ink-${sequence}`, method, target: { id: string(body.id) }, outcome: "unknown", message: "绘图保存结果未知，未自动重试。" };
      current.graph = graph; current.revision = Number(current.revision) + 1;
      return { id: `ink-${sequence}`, method, target: { id: string(body.id) }, outcome: "succeeded", message: "隔离图保存；未访问真实 Host。", evidence: { kind: "canonical" }, value: { ok: true, workflow: copy(current) } };
    },
  };
}

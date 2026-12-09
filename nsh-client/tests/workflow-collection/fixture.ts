import { object, string, type FeatureClient, type Json, type JsonObject } from "../../src/features/contracts";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";

export const copy = <Value,>(value: Value): Value => JSON.parse(JSON.stringify(value));
export const collectionGraph: JsonObject = {
  nodes: [
    { id: "prompt-a", kind: "prompt", at: { x: 0, y: 0 }, size: { width: 240, height: 180 }, locked: false, fields: { text: "Prepare release" } },
    { id: "approval-a", kind: "approval", at: { x: 360, y: 0 }, size: { width: 240, height: 150 }, locked: false, fields: { question: "Approve release" } },
    { id: "locked-a", kind: "output", at: { x: 720, y: 0 }, size: { width: 240, height: 150 }, locked: true, fields: { target: "notify" } },
    { id: "note-a", kind: "note", at: { x: 0, y: 280 }, size: { width: 220, height: 160 }, locked: false, fields: { text: "Review checklist\nKeep original source", tone: "blue" } },
    { id: "text-a", kind: "text", at: { x: 360, y: 280 }, size: { width: 260, height: 150 }, locked: false, fields: { text: "Release overview", font: 24, align: "center", bold: true } },
    { id: "shape-a", kind: "shape", at: { x: 720, y: 280 }, size: { width: 240, height: 180 }, locked: false, fields: { text: "Ship", shape: "diamond", fill: "violet" } },
  ],
  edges: [{ id: "prompt-a>approval-a:text", from: "prompt-a", to: "approval-a", type: "text", branch: null }, { id: "approval-a>locked-a:text", from: "approval-a", to: "locked-a", type: "text", branch: null }],
  strokes: [],
};
export const annotationGraph: JsonObject = {
  nodes: [
    { id: "note-gallery", kind: "note", at: { x: 0, y: 0 }, size: { width: 220, height: 170 }, locked: false, fields: { text: "Release checklist\nReview changes\nKeep receipts", tone: "yellow" } },
    { id: "text-gallery", kind: "text", at: { x: 260, y: 0 }, size: { width: 260, height: 170 }, locked: false, fields: { text: "Release overview", font: 24, align: "center", bold: true } },
    ...["rectangle", "ellipse", "diamond", "triangle"].map((shape, index) => ({ id: `shape-${shape}`, kind: "shape", at: { x: index % 2 * 260, y: 240 + Math.floor(index / 2) * 240 }, size: { width: 220, height: 180 }, locked: false, fields: { shape, text: ["Plan", "Review", "Ship", "Start"][index], fill: ["blue", "green", "violet", "orange"][index] } })),
  ], edges: [], strokes: [],
};

export function collectionClient(changed: (request: JsonObject) => void): FeatureClient {
  const workflows: JsonObject[] = [
    { id: "collection", title: "Collection workspace", graph: copy(collectionGraph) },
    { id: "annotations", title: "Annotation gallery", graph: copy(annotationGraph) },
    { id: "readonly", title: "Read only annotations", graph: copy(annotationGraph), editMode: "readOnly" },
    { id: "unknown", title: "Unconfirmed collection", graph: copy(collectionGraph) },
  ].map(row => ({ revision: 21, source: "graph", enabled: true, ...row }) as JsonObject);
  let sequence = 0;
  return {
    online: () => true, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body): Promise<Json> {
      if (method === "workflows") return { workflows: copy(workflows) };
      if (method === "workflow") return { workflow: copy(workflows.find(row => row.id === body.id)!) };
      if (method === "workflowVersions") return { versions: [] };
      throw new Error(`Unrelated collection read refused: ${method}`);
    },
    async mutate(method, body) {
      if (method !== "saveWorkflowGraph") throw new Error(`Unrelated collection action refused: ${method}`);
      const current = workflows.find(row => row.id === body.id);
      if (!current || current.editMode === "readOnly" || body.baseRevision !== current.revision) throw new Error("Wrong collection target or revision");
      const graph = copy(object(body.graph)); const problem = validate(graph as unknown as Graph);
      if (problem) throw new Error(`Official validator refused collection: ${problem.message}`);
      changed({ method, body: copy(body), count: ++sequence });
      if (body.id === "unknown") return { id: `collection-${sequence}`, method, target: { id: string(body.id) }, outcome: "unknown", message: "集合保存结果未知，未自动重试。" };
      current.graph = graph; current.revision = Number(current.revision) + 1;
      return { id: `collection-${sequence}`, method, target: { id: string(body.id) }, outcome: "succeeded", message: "隔离集合保存；无真实 Host。", evidence: { kind: "canonical" }, value: { ok: true, workflow: copy(current) } };
    },
  };
}

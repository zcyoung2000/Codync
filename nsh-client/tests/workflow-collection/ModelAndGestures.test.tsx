import { expect, open, test, type App } from "nsh/test";
import { array, object, type JsonObject } from "../../src/features/contracts";
import { chooseWorkflowNodes, deleteWorkflowNodes, duplicateWorkflowNodes, marqueeWorkflowNodes, moveWorkflowNodes, WorkflowCollectionMove } from "../../src/features/workflows/collection";
import { workflowAnnotationStyle } from "../../src/features/workflows/WorkflowAnnotation";
import { deleteSelection, duplicateNodes, moveNodes } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/edit";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";
import { annotationGraph, collectionGraph, copy } from "./fixture";

const proof = (app: App) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));
const oracle = (graph: JsonObject) => graph as unknown as Graph;

test("collection selection keeps a clicked group, Shift toggles and marquee skips locked nodes", () => {
  expect(chooseWorkflowNodes(["prompt-a", "approval-a"], "prompt-a", false)).toEqual(["prompt-a", "approval-a"]);
  expect(chooseWorkflowNodes(["prompt-a"], "approval-a", true)).toEqual(["prompt-a", "approval-a"]);
  expect(chooseWorkflowNodes(["prompt-a", "approval-a"], "prompt-a", true)).toEqual(["approval-a"]);
  const boxes = array(collectionGraph.nodes).map(object).map(node => ({ id: String(node.id), ...object(node.at), ...object(node.size) })) as { id: string; x: number; y: number; width: number; height: number }[];
  expect(marqueeWorkflowNodes(collectionGraph, boxes, { x: -16, y: -16 }, { x: 1000, y: 220 })).toEqual(["prompt-a", "approval-a"]);
  expect(marqueeWorkflowNodes(collectionGraph, boxes, { x: 640, y: 470 }, { x: -16, y: 260 }, ["prompt-a"])).toEqual(["prompt-a", "note-a", "text-a"]);
});

test("collection movement and deletion match the official locked and eight-point-grid semantics", () => {
  const graph = copy(collectionGraph); const original = JSON.stringify(graph);
  const ids = ["prompt-a", "approval-a", "locked-a"];
  const origins = new Map(oracle(graph).nodes.filter(node => ids.includes(node.id)).map(node => [node.id, node.at]));
  const moved = moveWorkflowNodes(graph, ids, { x: 19, y: -10 });
  expect(moved).toEqual(moveNodes(oracle(graph), origins, 19, -10));
  expect(deleteWorkflowNodes(graph, ids)).toEqual(deleteSelection(oracle(graph), new Set(ids), new Set()));
  expect(JSON.stringify(graph)).toBe(original); expect(validate(oracle(moved))).toBe(null);
  expect(moveWorkflowNodes(graph, ["locked-a"], { x: 40, y: 40 })).toBe(graph);
});

test("collection duplicate clones fields and internal edges with official offset and fresh identities", () => {
  const graph = copy(collectionGraph); const ids = ["prompt-a", "approval-a", "locked-a", "note-a"];
  let sequence = 0;
  const actual = duplicateWorkflowNodes(graph, ids, () => `copy-${++sequence}`);
  const originalClone = Object.getOwnPropertyDescriptor(globalThis, "structuredClone");
  if (!originalClone) Object.defineProperty(globalThis, "structuredClone", { value: copy, configurable: true });
  let expected: ReturnType<typeof duplicateNodes>;
  try { expected = duplicateNodes(oracle(graph), new Set(ids)); }
  finally { if (!originalClone) Reflect.deleteProperty(globalThis, "structuredClone"); }
  const replacement = new Map(expected.ids.map((id, index) => [id, actual.ids[index]]));
  const normalize = (value: unknown): unknown => typeof value === "string" ? [...replacement].reduce((text, [from, to]) => text.split(from).join(to), value) : Array.isArray(value) ? value.map(normalize) : value && typeof value === "object" ? Object.fromEntries(Object.entries(value).map(([key, nested]) => [key, normalize(nested)])) : value;
  expect(actual.graph).toEqual(normalize(expected.graph));
  expect(array(actual.graph.strokes)).toEqual(collectionGraph.strokes);
  expect(object((actual.graph.nodes as JsonObject[]).find(node => node.id === "copy-3")).locked).toBe(true);
  expect(validate(oracle(actual.graph))).toBe(null);
  expect(actual.graph.nodes).not.toBe(graph.nodes);
});

test("collection drag binds original graph, identity, selection, scale and one release", () => {
  const graph = copy(collectionGraph); const ids = ["note-a", "text-a"];
  const capture = new WorkflowCollectionMove("flow", graph, ids, 0.5);
  expect(capture.finish("flow", graph, ids, true, { x: 12, y: 8 })).toEqual(moveWorkflowNodes(graph, ids, { x: 24, y: 16 }));
  expect(capture.finish("flow", graph, ids, true, { x: 12, y: 8 })).toBe(null);
  for (const change of ["workflow", "graph", "selection", "readonly"]) {
    const current = new WorkflowCollectionMove("flow", graph, ids, 1);
    expect(current.finish(change === "workflow" ? "other" : "flow", change === "graph" ? copy(graph) : graph, change === "selection" ? ["note-a"] : ids, change !== "readonly", { x: 8, y: 8 })).toBe(null);
  }
});

test("collection limits refuse atomic overflow and preserve unrelated source data", () => {
  const graph = copy(collectionGraph); const before = JSON.stringify(graph);
  expect(() => moveWorkflowNodes(graph, ["prompt-a"], { x: 2_000_000, y: 0 })).toThrow("坐标范围");
  expect(() => duplicateWorkflowNodes(graph, ["prompt-a"], () => "prompt-a")).toThrow("编号冲突");
  const full = { ...graph, nodes: Array.from({ length: 200 }, (_, index) => ({ ...object((graph.nodes as JsonObject[])[0]), id: `node-${index}` })) };
  expect(() => duplicateWorkflowNodes(full, ["node-0"])).toThrow("限制");
  expect(JSON.stringify(graph)).toBe(before);
});

test("annotation presentation honors font alignment bold tone and fixed note height without rewriting fields", () => {
  const graph = copy(annotationGraph); const before = JSON.stringify(graph);
  const text = (graph.nodes as JsonObject[]).find(node => node.id === "text-gallery")!;
  const note = (graph.nodes as JsonObject[]).find(node => node.id === "note-gallery")!;
  expect(workflowAnnotationStyle(text)).toMatchObject({ fontSize: 24, fontWeight: "bold", textAlign: "center" });
  expect(workflowAnnotationStyle(text).height).toBe(undefined);
  expect(workflowAnnotationStyle(note)).toMatchObject({ height: 170, background: "#ff9800", color: "#1c1c1e" });
  expect(workflowAnnotationStyle({ ...text, fields: { text: "Right", align: "trailing", font: 96 } })).toMatchObject({ fontSize: 96, textAlign: "right", fontWeight: "normal" });
  expect(validate(oracle(graph))).toBe(null); expect(JSON.stringify(graph)).toBe(before);
});

test("headless collection modifiers and focused commands change only the selected unlocked graph nodes", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 900, platform: "linux" });
  await app.setViewport(1200, 900); await app.waitUntil(() => proof(app).camera.scale !== 1, { timeout: 30_000 });
  await app.press("id:workflow-tool-select"); await app.press("id:workflow-canvas-node-text-a");
  await app.keyboard.down("shift");
  try { await app.press("id:workflow-canvas-node-note-a"); } finally { await app.keyboard.up("shift"); }
  expect(proof(app).selected).toEqual(["text-a", "note-a"]);
  await app.press("id:workflow-canvas-node-text-a"); expect(proof(app).selected.length).toBe(2);
  await app.keyboard.down("shift");
  try { await app.press("id:workflow-canvas-node-note-a"); } finally { await app.keyboard.up("shift"); }
  expect(proof(app).selected).toEqual(["text-a"]);
  await app.keyboard.press("mod+a"); expect(proof(app).selected.length).toBe(5); expect(proof(app).selected.includes("locked-a")).toBe(false);
  await app.keyboard.press("right"); await app.keyboard.press("shift+down");
  expect(proof(app).graph).toEqual(moveWorkflowNodes(collectionGraph, proof(app).selected, { x: 8, y: 32 }));
  await app.keyboard.press("mod+d"); expect(proof(app).graph.nodes.length).toBe(11);
  await app.keyboard.press("delete"); expect(proof(app).graph.nodes.length).toBe(6);
  expect(proof(app).edits).toBe(4);
}, 60_000);

test("headless marquee selects intersected annotations, extends with Shift and cancels without changing selection", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 900, platform: "linux" });
  await app.setViewport(1200, 900); await app.waitUntil(() => proof(app).camera.scale !== 1, { timeout: 30_000 });
  await app.press("id:workflow-tool-select");
  const point = (horizontal: number, vertical: number) => ({ x: proof(app).camera.x + horizontal * proof(app).camera.scale, y: proof(app).camera.y + vertical * proof(app).camera.scale });
  await app.touch([{ id: 1, actions: [{ type: "down", target: "id:workflow-selection-surface", position: point(-16, 260) }, { type: "move", position: point(640, 470) }, { type: "up" }] }]);
  expect(proof(app).selected).toEqual(["note-a", "text-a"]);
  await app.touch([{ id: 2, actions: [{ type: "down", target: "id:workflow-selection-surface", position: point(-16, -16) }, { type: "move", position: point(640, 220) }, { type: "cancel" }] }]);
  expect(proof(app).selected).toEqual(["note-a", "text-a"]); expect(app.count("id:workflow-selection-rectangle")).toBe(0);
  await app.keyboard.down("shift");
  try { await app.touch([{ id: 3, actions: [{ type: "down", target: "id:workflow-selection-surface", position: point(-16, -16) }, { type: "move", position: point(640, 220) }, { type: "up" }] }]); } finally { await app.keyboard.up("shift"); }
  expect(proof(app).selected).toEqual(["note-a", "text-a", "prompt-a", "approval-a"]);
  expect(proof(app).edits).toBe(0); expect(proof(app).graph).toEqual(collectionGraph);
}, 60_000);

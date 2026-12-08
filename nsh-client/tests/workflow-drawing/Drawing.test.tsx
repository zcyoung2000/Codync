import { expect, open, test, type App } from "nsh/test";
import { object, type JsonObject } from "../../src/features/contracts";
import { WorkflowInkGesture, workflowDrawingProblem } from "../../src/features/workflows/drawing";
import { GraphHistory } from "../../src/features/workflows/history";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";
import { copy, emptyInk, savedInk, stepInk } from "./fixture";

const screenshots = "/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/";
const proof = (app: App) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));
const camera = { x: 40, y: 80, scale: 0.5 };
const officialProblem = (graph: JsonObject) => validate(graph as unknown as Graph);

test("pen and marker use official graph-space widths, screen sampling and immutable wire fields", () => {
  const graph = copy(emptyInk); const original = JSON.stringify(graph);
  const pen = new WorkflowInkGesture("ink", graph, "pen", camera, { x: 100, y: 100 }, "#1c1c1e", "pen-a");
  pen.sample({ x: 100.5, y: 100 }); pen.sample({ x: 110, y: 105 });
  const next = pen.finish("ink", graph, true, "pen")!;
  expect(next.strokes).toEqual([{ id: "pen-a", brush: "pen", color: "#1c1c1e", width: 5, points: [{ x: 120, y: 40 }, { x: 140, y: 50 }] }]);
  expect(next.nodes).toBe(graph.nodes); expect(next.edges).toBe(graph.edges);
  expect(JSON.stringify(graph)).toBe(original); expect(officialProblem(next)).toBe(null);
  const marker = new WorkflowInkGesture("ink", graph, "marker", camera, { x: 0, y: 0 });
  marker.sample({ x: 30, y: 10 });
  expect(object((marker.finish("ink", graph, true, "marker")!.strokes as JsonObject[])[0]).width).toBe(28);
  expect(pen.finish("ink", graph, true, "pen")).toBe(null);
});

test("eraser removes whole strokes by official sample radius and a gesture is one reversible graph edit", () => {
  const graph = copy(savedInk); const original = JSON.stringify(graph);
  const eraser = new WorkflowInkGesture("ink", graph, "eraser", camera, { x: 0, y: 0 });
  eraser.sample({ x: -10, y: 100 });
  const next = eraser.finish("ink", graph, true, "eraser")!;
  expect((next.strokes as JsonObject[]).map(stroke => stroke.id)).toEqual(["saved-pen"]);
  expect(JSON.stringify(graph)).toBe(original); expect(officialProblem(next)).toBe(null);
  const history = new GraphHistory(); history.record(graph, next);
  expect(history.undo(next)).toEqual(graph); expect(history.canUndo()).toBe(false);
  expect(history.redo(graph)).toEqual(next);
  const miss = new WorkflowInkGesture("ink", graph, "eraser", camera, { x: 0, y: 0 });
  miss.sample({ x: 900, y: 900 }); expect(miss.finish("ink", graph, true, "eraser")).toBe(null);
});

test("changed workflow, graph object, readonly, tool, cancellation and click never commit stale drawings", () => {
  for (const change of ["workflow", "graph", "readonly", "tool", "cancel", "click"]) {
    const graph = copy(emptyInk); const stroke = new WorkflowInkGesture("ink", graph, "pen", camera, { x: 0, y: 0 });
    if (change !== "click") stroke.sample({ x: 30, y: 10 });
    if (change === "cancel") stroke.cancel();
    expect(stroke.finish(change === "workflow" ? "other" : "ink", change === "graph" ? copy(graph) : graph, change !== "readonly", change === "tool" ? "marker" : "pen")).toBe(null);
    expect(graph).toEqual(emptyInk);
  }
});

test("ink bounds reject unsupported data and overflow without truncating or replacing original drawings", () => {
  const graph = copy(emptyInk);
  const excessive = new WorkflowInkGesture("ink", graph, "pen", { x: 0, y: 0, scale: 1 }, { x: 0, y: 0 });
  for (let index = 1; index <= 2000; index++) excessive.sample({ x: index * 2, y: 0 });
  expect(excessive.error()).not.toBe(null); expect(excessive.finish("ink", graph, true, "pen")).toBe(null);
  expect(excessive.preview()).toBe(graph);
  const invalid = new WorkflowInkGesture("ink", graph, "pen", camera, { x: Number.NaN, y: 0 });
  expect(invalid.finish("ink", graph, true, "pen")).toBe(null);
  const legacy = { ...copy(savedInk), strokes: [{ id: "original", brush: "future", color: "red", width: 2, points: [] }] };
  const original = JSON.stringify(legacy);
  expect(workflowDrawingProblem(legacy)).not.toBe(null);
  const refused = new WorkflowInkGesture("ink", legacy, "eraser", camera, { x: 0, y: 0 });
  refused.sample({ x: 10, y: 10 }); expect(refused.finish("ink", legacy, true, "eraser")).toBe(null);
  expect(JSON.stringify(legacy)).toBe(original);
  const full = { ...graph, strokes: Array.from({ length: 500 }, (_, index) => ({ id: `stroke-${index}`, brush: "pen", color: "black", width: 1, points: [] })) };
  expect(new WorkflowInkGesture("ink", full, "pen", camera, { x: 0, y: 0 }).error()).not.toBe(null);
});

test("real TSX drawing saves two brushes with one-step undo redo and the original revision", async () => {
  const app = await open("./App.tsx", { width: 1300, height: 850, platform: "macos", colorScheme: "light" });
  await app.setViewport(1300, 850); await app.press("label:Ink workspace");
  await app.waitUntil(() => app.enabled("id:workflow-tool-pen"), { timeout: 30_000 }); await app.wait(250);
  await app.press("id:workflow-tool-pen"); await app.drag("id:workflow-ink-surface", { x: 120, y: -60 });
  expect(app.enabled("label:保存")).toBe(true); expect(proof(app).count).toBe(0);
  await app.press("id:workflow-tool-marker"); await app.drag("id:workflow-ink-surface", { x: -120, y: 50 });
  await app.press("label:撤销图编辑"); expect(app.enabled("label:重做图编辑")).toBe(true);
  await app.press("label:重做图编辑");
  await app.screenshot(`${screenshots}workflow-drawing-brushes-light.png`);
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  const request = proof(app);
  expect(request.method).toBe("saveWorkflowGraph"); expect(request.body.id).toBe("ink"); expect(request.body.baseRevision).toBe(12);
  expect(request.body.graph.strokes.length).toBe(2);
  expect(request.body.graph.strokes.map((stroke: JsonObject) => stroke.brush)).toEqual(["pen", "marker"]);
  expect(request.body.graph.strokes.map((stroke: JsonObject) => stroke.width)).toEqual([2.5, 14]);
  expect(request.body.graph.strokes.every((stroke: { points: unknown[] }) => stroke.points.length > 1)).toBe(true);
  expect(request.body.graph.nodes).toEqual([]); expect(request.body.graph.edges).toEqual([]);
  expect(app.enabled("label:保存")).toBe(false);
}, 60_000);

test("real TSX eraser persists stroke removal without changing execution nodes or dispatching twice", async () => {
  const app = await open("./App.tsx", { width: 1300, height: 850, platform: "macos", colorScheme: "light" });
  await app.setViewport(1300, 850); await app.press("label:Ink workspace");
  await app.waitUntil(() => app.enabled("id:workflow-tool-pen"), { timeout: 30_000 }); await app.wait(250);
  await app.press("id:workflow-tool-pen"); await app.drag("id:workflow-ink-surface", { x: 80, y: 0 });
  await app.press("id:workflow-tool-eraser"); await app.drag("id:workflow-ink-surface", { x: 80, y: 0 });
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  expect(proof(app).body.graph).toEqual(emptyInk);
  expect(app.enabled("label:保存")).toBe(false);
}, 60_000);

test("saved colors render in dark readonly canvas and Unknown disables the new drawing seam", async () => {
  const app = await open("./App.tsx", { width: 800, height: 650, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 650); await app.press("label:Saved drawings");
  await app.waitUntil(() => app.count("id:workflow-fit") === 1, { timeout: 30_000 }); await app.wait(250);
  expect(app.enabled("id:workflow-tool-pen")).toBe(false); expect(app.count("id:workflow-ink-surface")).toBe(0);
  await app.screenshot(`${screenshots}workflow-drawing-saved-dark.png`);
  await app.press("label:Unconfirmed drawing");
  await app.waitUntil(() => app.enabled("id:workflow-tool-pen"), { timeout: 30_000 }); await app.wait(250);
  await app.press("id:workflow-tool-pen"); await app.drag("id:workflow-ink-surface", { x: 70, y: -40 });
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  expect(app.texts()).toContain("绘图保存结果未知，未自动重试。");
  expect(app.enabled("id:workflow-tool-pen")).toBe(false); expect(app.enabled("id:workflow-tool-marker")).toBe(false); expect(app.enabled("id:workflow-tool-eraser")).toBe(false);
  expect(app.count("id:workflow-ink-surface")).toBe(0); expect(app.enabled("label:保存")).toBe(false);
  expect(app.enabled("label:撤销图编辑")).toBe(false); expect(app.enabled("label:重做图编辑")).toBe(false);
  expect(proof(app).body.id).toBe("unknown"); expect(proof(app).body.graph.strokes.length).toBe(3);
  await app.screenshot(`${screenshots}workflow-drawing-unknown-dark.png`);
}, 60_000);

test("drawing over a rendered execution card retains its official fields and never drags or opens the node", async () => {
  const app = await open("./App.tsx", { width: 1300, height: 850, platform: "macos", colorScheme: "light" });
  await app.setViewport(1300, 850); await app.press("label:Draw over execution step");
  await app.waitUntil(() => app.enabled("id:workflow-tool-pen"), { timeout: 30_000 }); await app.wait(250);
  expect(app.texts()).toContain("Release note");
  expect(app.count("id:workflow-canvas-edit-exec-a")).toBe(1);
  await app.press("id:workflow-tool-pen"); await app.drag("id:workflow-ink-surface", { x: 220, y: -160 });
  expect(app.count("id:workflow-node-properties")).toBe(0);
  await app.screenshot(`${screenshots}workflow-drawing-step-light.png`);
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  const request = proof(app);
  expect(request.body.id).toBe("step"); expect(request.body.baseRevision).toBe(12);
  expect(request.body.graph.nodes).toEqual(stepInk.nodes); expect(request.body.graph.edges).toEqual(stepInk.edges);
  expect(request.body.graph.strokes.length).toBe(1);
  expect(request.body.graph.strokes[0].width >= 1.25 && request.body.graph.strokes[0].width <= 10).toBe(true);
}, 60_000);

import { expect, open, test } from "nsh/test";
import { object, type JsonObject } from "../../src/features/contracts";
import { WorkflowLinkGesture, workflowConnectionAnchor, workflowConnectionHasInput, workflowConnectionOutputs, workflowInputAt } from "../../src/features/workflows/connections";
import { minimapCameraAt, workflowMapBounds, workflowMapPoint, workflowMapRects } from "../../src/features/workflows/WorkflowMinimap";
import { createWorkflowPinStore, normalizeWorkflowPins, updateWorkflowPins } from "../../src/features/workflows/pins";
import { ports } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";
import { boundsOf, minimapPoint } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/camera";
import { linkGraph, copy } from "./fixture";

const camera = { x: 80, y: 100, scale: 0.65 };
const proof = (app: Awaited<ReturnType<typeof open>>) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));

test("direct link ports match official kinds branches and measured input bounds", () => {
  for (const kind of ["trigger", "prompt", "agent", "condition", "approval", "output", "text", "note", "shape"]) {
    const [inputs, outputs] = ports(kind);
    expect(workflowConnectionHasInput({ kind })).toBe(inputs.length > 0);
    expect(workflowConnectionOutputs({ kind })).toEqual(!outputs.length ? [] : kind === "condition" ? ["yes", "no"] : [""]);
  }
  const branch = object((linkGraph.nodes as JsonObject[])[1]);
  expect(workflowConnectionAnchor(branch, "yes", "output", 200)).toEqual({ x: 534, y: 184 });
  expect(workflowConnectionAnchor(branch, "no", "output", 200)).toEqual({ x: 534, y: 264 });
  const heights = new Map([["branch", 200]]);
  expect(workflowInputAt(linkGraph, { x: 246, y: 220 }, 0.65, heights)).toBe("branch");
  expect(workflowInputAt(linkGraph, { x: 258, y: 220 }, 0.65, heights)).toBe(null);
  expect(workflowInputAt(linkGraph, { x: -134, y: 210 }, 0.65, heights)).toBe(null);
  expect(workflowInputAt(linkGraph, { x: 246, y: 220 }, NaN, heights)).toBe(null);
});

test("link admission survives one release only and rejects stale asynchronous identity graph readonly mode or cancellation", async () => {
  const make = () => new WorkflowLinkGesture("links", linkGraph, "source", "", 9, camera, "pan");
  const valid = make(); expect(valid.release(8)).toBe(false); expect(valid.release(9)).toBe(true); expect(valid.release(9)).toBe(false);
  for (const change of ["identity", "graph", "readonly", "mode", "cancel"]) {
    const ticket = make(); expect(ticket.release(9)).toBe(true);
    if (change === "cancel") ticket.cancel();
    await Promise.resolve();
    expect(ticket.matches(change === "identity" ? "other" : "links", change === "graph" ? copy(linkGraph) : linkGraph, change !== "readonly", change === "mode" ? "select" : "pan")).toBe(false);
  }
  camera.x = 90; expect(valid.camera.x).toBe(80); camera.x = 80;
});

test("minimap follows official padded bounds measured heights and jump center without graph mutation", () => {
  const before = JSON.stringify(linkGraph);
  const heights = new Map([["source", 240], ["branch", 180]]);
  const rects = workflowMapRects(linkGraph, heights);
  expect(rects[0].height).toBe(240);
  expect(workflowMapBounds(rects)).toEqual(boundsOf(rects));
  const point = { x: 31, y: 72 }; const bounds = boundsOf(rects);
  expect(workflowMapPoint(point, bounds)).toEqual(minimapPoint(point, bounds, { width: 160, height: 100 }));
  const next = minimapCameraAt(camera, { width: 1000, height: 600 }, linkGraph, { x: 80, y: 50 }, heights);
  expect(next).toEqual({ scale: camera.scale, x: 500 - (bounds.x + bounds.width / 2) * camera.scale, y: 300 - (bounds.y + bounds.height / 2) * camera.scale });
  expect(JSON.stringify(linkGraph)).toBe(before);
});

test("local pins serialize concurrent intent cap at twenty and retain durable values after failed storage", async () => {
  let saved = "[]"; let rejectWrite = false;
  const pins = createWorkflowPinStore({ async getItem() { return saved; }, async setItem(_key, value) { if (rejectWrite) throw new Error("disk refused"); saved = value; } });
  await pins.settle(); await Promise.all([pins.update("first", true), pins.update("second", true)]);
  expect(pins.ids()).toEqual(["first", "second"]); expect(JSON.parse(saved)).toEqual(pins.ids());
  await pins.update("first", false); rejectWrite = true;
  try { await pins.update("third", true); } catch {}
  await pins.settle(); expect(pins.ids()).toEqual(["second"]); expect(JSON.parse(saved)).toEqual(["second"]); expect(pins.busy()).toBe(false); expect(pins.error().length > 0).toBe(true);
  const full = Array.from({ length: 20 }, (_, index) => `pin-${index}`);
  expect(updateWorkflowPins(full, "last", true)).toEqual([...full.slice(1), "last"]);
  expect(normalizeWorkflowPins(["first", "first", null, "", "second"])).toEqual(["first", "second"]);
  let overwritten = false;
  const corrupt = createWorkflowPinStore({ async getItem() { return "broken"; }, async setItem() { overwritten = true; } });
  await corrupt.settle(); expect(corrupt.ready()).toBe(false);
  try { await corrupt.update("first", true); } catch {}
  expect(overwritten).toBe(false);
});

test("headless responder cancel and multitouch never commit a link", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 800, platform: "linux" });
  await app.waitUntil(() => proof(app).camera.scale !== 1, { timeout: 30_000 });
  const output = "id:workflow-connection-output-source-default";
  await app.touch([{ id: 1, actions: [{ type: "down", target: output }, { type: "move", position: { x: 100, y: 10 } }, { type: "cancel" }] }]);
  await app.touch([{ id: 2, actions: [{ type: "down", target: output }, { type: "pause" }, { type: "up" }] }, { id: 3, actions: [{ type: "pause" }, { type: "down", target: output }, { type: "up" }] }]);
  expect(proof(app).edits).toBe(0); expect(proof(app).graph).toEqual(linkGraph);
}, 60_000);

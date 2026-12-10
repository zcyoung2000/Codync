import { expect, open, test } from "nsh/test";
import { FIT_MARGIN, fitCamera, nodeDragDelta, wheelCamera, worldPoint, zoomAt, type Camera } from "../../src/features/workflows/camera";
import { graph } from "./fixture";

const near = (actual: number, expected: number) => expect(Math.abs(actual - expected) < 0.01).toBe(true);
const proof = (app: Awaited<ReturnType<typeof open>>) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));
const screenshotRoot = ".nsh/validation-tsx/";

test("camera math preserves the zoom anchor, official scale limits and graph-space drag units", () => {
  const camera: Camera = { x: -130, y: 80, scale: 0.7 };
  const anchor = { x: 420, y: 250 };
  const before = worldPoint(camera, anchor);
  const zoomed = zoomAt(camera, anchor, 1.2);
  near(worldPoint(zoomed, anchor).x, before.x); near(worldPoint(zoomed, anchor).y, before.y);
  expect(zoomAt(camera, anchor, 1e9).scale).toBe(2);
  expect(zoomAt(camera, anchor, 1e-9).scale).toBe(0.25);
  expect(zoomAt(camera, anchor, NaN)).toBe(camera);
  expect(zoomAt(camera, anchor, -1)).toBe(camera);
  expect(nodeDragDelta({ x: 90, y: -30 }, 0.5)).toEqual({ x: 180, y: -60 });
});

test("fit handles negative bounds, all nodes, empty canvas and minimum scale without rewriting graph", () => {
  const rects = [{ x: -200, y: -100, width: 300, height: 180 }, { x: 900, y: 400, width: 280, height: 220 }];
  const original = JSON.stringify(rects);
  const view = { width: 1000, height: 700 };
  const camera = fitCamera(rects, view);
  for (const rect of rects) {
    expect(rect.x * camera.scale + camera.x >= FIT_MARGIN - 0.01).toBe(true);
    expect(rect.y * camera.scale + camera.y >= FIT_MARGIN - 0.01).toBe(true);
    expect((rect.x + rect.width) * camera.scale + camera.x <= view.width - FIT_MARGIN + 0.01).toBe(true);
    expect((rect.y + rect.height) * camera.scale + camera.y <= view.height - FIT_MARGIN + 0.01).toBe(true);
  }
  expect(JSON.stringify(rects)).toBe(original);
  expect(fitCamera([], view)).toEqual({ x: 500, y: 350, scale: 1 });
  expect(fitCamera([{ x: 0, y: 0, width: 100000, height: 1 }], view).scale).toBe(0.25);
});

test("NSH wheel adapter separates pan, modifier wheel and precise Control pinch units", () => {
  const camera = { x: 10, y: 20, scale: 1 };
  const anchor = { x: 300, y: 200 };
  expect(wheelCamera(camera, { delta: { x: 40, y: -25 }, deltaMode: "points", control: false, platform: false }, anchor)).toEqual({ x: -30, y: 45, scale: 1 });
  for (const input of [{ deltaMode: "points" as const, control: true, platform: false, ratio: 0.007 }, { deltaMode: "lines" as const, control: true, platform: false, ratio: 0.002 }, { deltaMode: "points" as const, control: false, platform: true, ratio: 0.002 }]) {
    const next = wheelCamera(camera, { ...input, delta: { x: 0, y: -10 } }, anchor);
    near(next.scale, Math.exp(10 * input.ratio));
    near(worldPoint(next, anchor).x, worldPoint(camera, anchor).x);
  }
});

test("real native canvas pans without editing graph and center zoom resets and clamps", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.setViewport(1200, 800);
  await app.waitUntil(() => proof(app).camera.scale < 1, { timeout: 30_000 });
  const before = proof(app);
  await app.drag("id:workflow-canvas-viewport", { x: 90, y: -30 });
  const panned = proof(app);
  near(panned.camera.x - before.camera.x, 90); near(panned.camera.y - before.camera.y, -30);
  expect(panned.graph).toEqual(graph); expect(panned.moves).toBe(0);
  const anchor = { x: panned.viewport.width / 2, y: panned.viewport.height / 2 };
  await app.press("id:workflow-zoom-in");
  const zoomed = proof(app);
  near(worldPoint(zoomed.camera, anchor).x, worldPoint(panned.camera, anchor).x);
  near(worldPoint(zoomed.camera, anchor).y, worldPoint(panned.camera, anchor).y);
  await app.press("id:workflow-actual-size"); expect(proof(app).camera.scale).toBe(1);
  for (let index = 0; index < 4; index++) await app.press("id:workflow-zoom-in");
  expect(proof(app).camera.scale).toBe(2); expect(app.enabled("id:workflow-zoom-in")).toBe(false);
  for (let index = 0; index < 12; index++) await app.press("id:workflow-zoom-out");
  expect(proof(app).camera.scale).toBe(0.25); expect(app.enabled("id:workflow-zoom-out")).toBe(false);
  expect(proof(app).graph).toEqual(graph); expect(proof(app).moves).toBe(0);
  await app.press("label:空画布");
  await app.waitUntil(() => proof(app).workflowId === "empty" && proof(app).camera.scale === 1, { timeout: 30_000 });
  await app.waitUntil(() => {
    const current = proof(app);
    return current.workflowId === "empty" && current.camera.scale === 1
      && Math.abs(current.camera.x - current.viewport.width / 2) < 0.01
      && Math.abs(current.camera.y - current.viewport.height / 2) < 0.01;
  }, { timeout: 30_000 });
  near(proof(app).camera.x, proof(app).viewport.width / 2); near(proof(app).camera.y, proof(app).viewport.height / 2);
}, 60_000);

test("transformed native node controls hit the original identity and read-only canvas navigation does not edit", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.setViewport(1200, 800);
  await app.waitUntil(() => proof(app).camera.scale < 1, { timeout: 30_000 });
  await app.press("id:workflow-canvas-edit-review");
  expect(proof(app).selection).toBe("review");
  await app.press("label:只读画布");
  await app.press("id:workflow-tool-select");
  await app.drag("id:workflow-canvas-node-review", { x: 60, y: 20 });
  expect(proof(app).moves).toBe(0); expect(proof(app).graph).toEqual(graph);
  await app.press("id:workflow-tool-pan");
  const before = proof(app).camera;
  await app.drag("id:workflow-canvas-viewport", { x: -60, y: 40 });
  near(proof(app).camera.x - before.x, -60); near(proof(app).camera.y - before.y, 40);
  expect(proof(app).moves).toBe(0);
}, 60_000);

test("native pan over a node preserves graph and select drag converts surface points to the original graph node", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.setViewport(1200, 800);
  await app.waitUntil(() => proof(app).camera.scale < 1, { timeout: 30_000 });
  const before = proof(app);
  await app.drag("id:workflow-canvas-node-review", { x: 60, y: 20 });
  expect(proof(app).moves).toBe(0); expect(proof(app).graph).toEqual(graph);
  near(proof(app).camera.x - before.camera.x, 60); near(proof(app).camera.y - before.camera.y, 20);
  await app.press("id:workflow-tool-select");
  const camera = proof(app).camera;
  await app.drag("id:workflow-canvas-node-review", { x: 60, y: 20 });
  const after = proof(app);
  expect(after.moves).toBe(1);
  near(after.graph.nodes[0].at.x, -240 + 60 / camera.scale);
  near(after.graph.nodes[0].at.y, -120 + 20 / camera.scale);
  expect(after.graph.nodes.slice(1)).toEqual(before.graph.nodes.slice(1));
  expect(after.graph.edges).toEqual(before.graph.edges);
  expect(after.camera).toEqual(camera);
  await app.drag("id:workflow-canvas-node-approval", { x: 30, y: 10 });
  expect(proof(app).moves).toBe(1);
}, 60_000);

test("actual Workflow page exposes camera controls with no Host mutation at explicit light and dark viewport sizes", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "macos", colorScheme: "light" });
  await app.setViewport(1200, 800);
  await app.press("label:Release pipeline");
  await app.waitFor("id:workflow-fit", { timeout: 30_000 });
  await app.wait(250);
  await app.press("id:workflow-fit");
  expect(app.enabled("label:保存")).toBe(false);
  expect(app.texts()).toContain("commands:0");
  await app.screenshot(`${screenshotRoot}workflow-camera-light.png`);
  await app.setViewport(800, 600); await app.setColorScheme("dark");
  await app.press("id:workflow-fit");
  expect(app.layout("id:workflow-canvas-viewport")!.width < 800).toBe(true);
  expect(app.enabled("label:保存")).toBe(false);
  await app.screenshot(`${screenshotRoot}workflow-camera-dark-800x600.png`);
  await app.press("id:workflow-actual-size");
  expect(app.texts()).toContain("100%");
  expect(app.enabled("label:保存")).toBe(false);
  await app.screenshot(`${screenshotRoot}workflow-camera-dark-100percent.png`);
  await app.press("label:Read only pipeline");
  await app.wait(250); await app.press("id:workflow-fit");
  expect(app.enabled("id:workflow-zoom-in")).toBe(true);
  expect(app.texts()).toContain("commands:0");
}, 60_000);

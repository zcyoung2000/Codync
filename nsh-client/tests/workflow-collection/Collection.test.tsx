import { expect, open, test, type App } from "nsh/test";
import type { JsonObject } from "../../src/features/contracts";
import { moveWorkflowNodes } from "../../src/features/workflows/collection";
import { collectionGraph } from "./fixture";

const screenshots = "/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/";
const proof = (app: App) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));

test("native collection drag moves selected unlocked nodes atomically in captured graph units", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 900, platform: "macos", colorScheme: "light" });
  await app.setViewport(1200, 900); await app.waitUntil(() => proof(app).camera.scale !== 1, { timeout: 30_000 });
  await app.press("id:workflow-tool-select"); await app.press("id:workflow-select-all");
  const before = proof(app);
  await app.drag("id:workflow-canvas-node-note-a", { x: 48, y: 24 });
  expect(proof(app).edits).toBe(1);
  expect(proof(app).graph).toEqual(moveWorkflowNodes(collectionGraph, before.selected, { x: 48 / before.camera.scale, y: 24 / before.camera.scale }));
  expect(proof(app).graph.nodes.find((node: JsonObject) => node.id === "locked-a")).toEqual((collectionGraph.nodes as JsonObject[]).find(node => node.id === "locked-a"));
}, 60_000);

test("actual collection page duplicates internal edges deletes copies and saves undo restored selection at original revision", async () => {
  const app = await open("./App.tsx", { width: 1440, height: 1100, platform: "macos", colorScheme: "light" });
  await app.setViewport(1440, 1100); await app.press("label:Collection workspace");
  await app.waitUntil(() => app.enabled("id:workflow-select-all"), { timeout: 30_000 }); await app.wait(250);
  await app.press("id:workflow-select-all"); expect(app.texts()).toContain("已选 5 个节点");
  await app.screenshot(`${screenshots}workflow-collection-selected-light.png`);
  await app.press("id:workflow-duplicate-selection"); await app.press("id:workflow-delete-selection");
  await app.press("label:撤销图编辑"); expect(app.enabled("label:重做图编辑")).toBe(true);
  await app.press("label:重做图编辑"); await app.press("label:撤销图编辑");
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  const request = proof(app);
  expect(request.body.id).toBe("collection"); expect(request.body.baseRevision).toBe(21);
  expect(request.body.graph.nodes.length).toBe(11); expect(request.body.graph.edges.length).toBe(3);
  expect(request.body.graph.nodes.slice(0, 6)).toEqual(collectionGraph.nodes);
  const copies = request.body.graph.nodes.slice(6) as JsonObject[];
  expect(copies.every(node => node.id !== "locked-a" && node.locked === false)).toBe(true);
  expect(request.body.graph.edges.slice(2).every((edge: JsonObject) => copies.some(node => node.id === edge.from) && copies.some(node => node.id === edge.to))).toBe(true);
  expect(app.enabled("label:保存")).toBe(false);
}, 60_000);

test("actual annotation gallery renders all shapes and saves typography through the existing field editor", async () => {
  const app = await open("./App.tsx", { width: 1440, height: 1100, platform: "macos", colorScheme: "light" });
  await app.setViewport(1440, 1100); await app.press("label:Annotation gallery");
  await app.waitUntil(() => app.enabled("id:workflow-select-all"), { timeout: 30_000 }); await app.wait(250);
  expect(app.count("id:workflow-annotation-note-gallery")).toBe(1); expect(app.count("id:workflow-annotation-text-gallery")).toBe(1);
  for (const shape of ["rectangle", "ellipse", "diamond", "triangle"]) expect(app.count(`id:workflow-annotation-shape-${shape}`)).toBe(1);
  await app.screenshot(`${screenshots}workflow-annotations-light.png`);
  await app.press("id:workflow-tool-select"); await app.press("id:workflow-canvas-node-text-gallery");
  await app.waitFor("label:文字字号", { timeout: 30_000 });
  await app.clear("label:文字字号"); await app.type("label:文字字号", "32"); await app.press("label:应用字号");
  await app.press("label:文字对齐"); await app.press("text:右对齐"); await app.press("label:文字粗体");
  await app.screenshot(`${screenshots}workflow-annotation-editor-light.png`);
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  const node = proof(app).body.graph.nodes.find((node: JsonObject) => node.id === "text-gallery");
  expect(node.fields).toEqual({ text: "Release overview", font: 32, align: "trailing", bold: false });
  expect(proof(app).body.id).toBe("annotations"); expect(proof(app).body.baseRevision).toBe(21);
}, 60_000);

test("native narrow readonly annotations and Unknown collection keep new editing actions disabled", async () => {
  const app = await open("./App.tsx", { width: 800, height: 1000, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 1000); await app.press("label:Read only annotations");
  await app.waitUntil(() => app.enabled("id:workflow-select-all"), { timeout: 30_000 }); await app.wait(250);
  await app.press("id:workflow-select-all");
  expect(app.enabled("id:workflow-duplicate-selection")).toBe(false); expect(app.enabled("id:workflow-delete-selection")).toBe(false);
  await app.screenshot(`${screenshots}workflow-annotations-readonly-dark.png`);
  await app.press("label:Unconfirmed collection"); await app.waitUntil(() => app.enabled("id:workflow-select-all"), { timeout: 30_000 });
  await app.press("id:workflow-select-all"); await app.press("id:workflow-duplicate-selection"); await app.press("label:保存");
  await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  expect(app.enabled("id:workflow-duplicate-selection")).toBe(false); expect(app.enabled("id:workflow-delete-selection")).toBe(false);
  expect(app.enabled("label:撤销图编辑")).toBe(false); expect(app.enabled("label:保存")).toBe(false);
  expect(app.texts()).toContain("集合保存结果未知，未自动重试。");
  await app.screenshot(`${screenshots}workflow-collection-unknown-dark.png`);
  expect(proof(app).count).toBe(1); expect(proof(app).body.id).toBe("unknown");
}, 60_000);

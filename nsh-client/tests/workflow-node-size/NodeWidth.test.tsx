import { expect, open, test } from "nsh/test";
import { normalizeWorkflowNodeWidth, workflowNodeSize, workflowNodeWidth } from "../../src/features/workflows/node-size";

test("node width editing bounds do not alter stored canonical dimensions", () => {
  expect(normalizeWorkflowNodeWidth("condition", "100")).toBe(260);
  expect(normalizeWorkflowNodeWidth("trigger", "900")).toBe(480);
  expect(normalizeWorkflowNodeWidth("note", "80")).toBe(160);
  for (const value of ["", "12px", "NaN", "-100", "200.5"]) expect(normalizeWorkflowNodeWidth("prompt", value)).toBe(null);
  expect(workflowNodeWidth({ kind: "prompt", size: { width: 800, height: 100 } })).toBe(800);
  expect(workflowNodeSize({ kind: "prompt" }, 500)).toEqual({ width: 500, height: 180 });
  expect(workflowNodeSize({ kind: "note", size: { width: 220, height: 224 } }, 400)).toEqual({ width: 400, height: 224 });
});

test("actual node width controls preserve undo identity and save complete Host Size", async () => {
  const app = await open("./App.tsx", { width: 1400, height: 900, platform: "macos" });
  await app.press("label:Editable");
  await app.press("id:workflow-canvas-edit-prompt-a");
  await app.press("label:选择与移动");
  await app.clear("id:workflow-node-width");
  await app.type("id:workflow-node-width", "700");
  await app.press("id:workflow-apply-node-width");
  expect(app.value("id:workflow-node-width")).toBe("640");
  await app.press("label:撤销图编辑");
  expect(app.value("id:workflow-node-width")).toBe("296");
  await app.press("label:重做图编辑");
  expect(app.value("id:workflow-node-width")).toBe("640");
  await app.press("id:workflow-canvas-node-note-a");
  await app.waitUntil(() => app.value("id:workflow-node-width") === "220", { timeout: 5_000 });
  expect(app.value("id:workflow-node-width")).toBe("220");
  await app.clear("id:workflow-node-width");
  await app.type("id:workflow-node-width", "400");
  await app.press("id:workflow-apply-node-width");
  await app.press("label:保存");
  const request = JSON.parse(app.texts().find(text => text.startsWith("request:"))!.slice(8));
  expect(request.method).toBe("saveWorkflowGraph");
  expect(request.body.baseRevision).toBe(7);
  expect(request.body.graph.nodes[0].size).toEqual({ width: 640, height: 180 });
  expect(request.body.graph.nodes[1].size).toEqual({ width: 400, height: 224 });
  expect(request.body.graph.nodes[1].fields.text).toBe("Keep this note's stored height.");
  expect(request.body.graph.nodes[2].size).toEqual({ width: 350, height: 240 });
  expect(request.body.graph.edges).toEqual([]);
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-node-width-final.png");
}, 30_000);

test("actual width controls reject invalid drafts and locked or noneditable targets", async () => {
  const app = await open("./App.tsx", { width: 1400, height: 900, platform: "macos" });
  await app.press("label:Editable");
  await app.press("id:workflow-canvas-edit-prompt-a");
  await app.press("label:选择与移动");
  await app.clear("id:workflow-node-width");
  await app.type("id:workflow-node-width", "12px");
  expect(app.enabled("id:workflow-apply-node-width")).toBe(false);
  await app.type("label:查找节点", "Locked");
  await app.press("id:workflow-canvas-node-locked-a");
  await app.waitUntil(() => app.value("id:workflow-node-width") === "350", { timeout: 5_000 });
  expect(app.enabled("id:workflow-apply-node-width")).toBe(false);
  expect(app.value("id:workflow-node-width")).toBe("350");
  for (const label of ["Read only", "Scripted"]) {
    await app.press(`label:${label}`);
    await app.press("id:workflow-canvas-edit-prompt-a");
    expect(app.enabled("id:workflow-apply-node-width")).toBe(false);
    expect(app.value("id:workflow-node-width")).toBe("296");
  }
  expect(app.texts()).toContain("request:");
}, 30_000);

test("actual width editor remains reachable in a narrow dark canvas", async () => {
  const app = await open("./App.tsx", { width: 800, height: 560, platform: "macos" });
  await app.setViewport(800, 560);
  await app.setColorScheme("dark");
  await app.press("label:Editable");
  await app.press("label:选择与移动");
  await app.press("id:workflow-canvas-node-prompt-a");
  await app.waitUntil(() => app.count("id:workflow-node-width") === 1, { timeout: 5_000 });
  expect(app.enabled("id:workflow-apply-node-width")).toBe(true);
  await app.clear("id:workflow-node-width");
  await app.type("id:workflow-node-width", "400");
  await app.press("id:workflow-apply-node-width");
  expect(app.value("id:workflow-node-width")).toBe("400");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-node-width-dark-narrow.png");
}, 30_000);

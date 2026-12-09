import { expect, open, test } from "nsh/test";
import { normalizeWorkflowNodeWidth, workflowNodeWidth, workflowNodeWidthBounds } from "../../src/features/workflows/node-size";

test("workflow node width uses official bounds and graph save payload", async () => {
  expect(workflowNodeWidthBounds("trigger")).toEqual({ min: 240, max: 480 });
  expect(normalizeWorkflowNodeWidth("condition", "100")).toBe(260);
  expect(normalizeWorkflowNodeWidth("prompt", "700")).toBe(640);
  expect(normalizeWorkflowNodeWidth("prompt", "12px")).toBe(null);
  expect(workflowNodeWidth({ kind: "agent", size: { width: 500 } })).toBe(500);

  const app = await open("./DomainFixture.tsx", { width: 1400, height: 900, platform: "macos" });
  await app.press("label:展示 workflows");
  await app.press("label:Review");
  await app.press("id:workflow-canvas-edit-prompt-a");
  expect(app.value("id:workflow-node-width")).toBe("296");
  await app.clear("id:workflow-node-width");
  await app.type("id:workflow-node-width", "700");
  await app.press("id:workflow-apply-node-width");
  expect(app.value("id:workflow-node-width")).toBe("640");
  await app.screenshot("../.nsh/validation-tsx/workflow-node-width.png");
  await app.press("label:保存");

  const request = JSON.parse(app.texts().find(text => text.startsWith("request:"))!.slice(8));
  expect(request.method).toBe("saveWorkflowGraph");
  expect(request.body.graph.nodes[0].size.width).toBe(640);
  expect(request.body.graph.nodes[0].size.height).toBe(180);
}, 30_000);

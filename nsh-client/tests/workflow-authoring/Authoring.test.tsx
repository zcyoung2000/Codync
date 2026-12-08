import { expect, open, test, type App } from "nsh/test";
import { object, type JsonObject } from "../../src/features/contracts";
import { connectWorkflowNodes, makeWorkflowNode, WORKFLOW_NODE_KINDS, workflowConnectionProblem, workflowGraphProblem, workflowTriggerChange } from "../../src/features/workflows/graph";
import { validate } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/validate";
import type { Graph } from "../../../official-electron/apps/desktop/src/renderer/views/workflows/workflow";
import { authoredGraph, copy } from "./fixture";

const screenshots = "/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/";
const proof = (app: App) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));
const officialProblem = (graph: JsonObject) => validate(graph as unknown as Graph);

test("all nine new node variants satisfy the independent official validator without an invented title field", () => {
  const nodes = WORKFLOW_NODE_KINDS.map((kind, index) => makeWorkflowNode(kind, { x: index * 10, y: 0 }, kind));
  const graph = { nodes, edges: [], strokes: [] };
  expect(officialProblem(graph)).toBe(null); expect(workflowGraphProblem(graph)).toBe(null);
  expect(nodes.every(node => !("title" in object(node.fields)))).toBe(true);
  expect(nodes.find(node => node.kind === "shape")!.fields).toEqual({ text: "", shape: "rectangle", fill: "gray" });
  expect(nodes.find(node => node.kind === "text")!.fields).toEqual({ text: "", font: 16, align: "leading", bold: false });
});

test("trigger transitions preserve Cron content and keep the actual Host timezone field in sync", () => {
  const trigger = makeWorkflowNode("trigger", { x: 0, y: 0 }, "trigger");
  const scheduled = { ...trigger, ...workflowTriggerChange(trigger, "schedule", { expression: "30 7 * * *", timeZone: "Asia/Shanghai" }) };
  expect(scheduled.fields).toEqual({ trigger: "schedule", timezone: "Asia/Shanghai" });
  expect(officialProblem({ nodes: [scheduled], edges: [], strokes: [] })).toBe(null);
  const shifted = { ...scheduled, ...workflowTriggerChange(scheduled, "schedule", { timeZone: "UTC" }) };
  expect(object(shifted.schedule).expression).toBe("30 7 * * *");
  expect(object(shifted.fields).timezone).toBe("UTC");
  const manual = { ...shifted, ...workflowTriggerChange(shifted, "manual") };
  expect(manual.schedule).toBe(null);
  expect(officialProblem({ nodes: [manual], edges: [], strokes: [] })).toBe(null);
});

test("connections respect real text ports, condition exclusivity and loops without modifying rejected graphs", () => {
  const base = copy(authoredGraph); const original = JSON.stringify(base);
  expect(workflowConnectionProblem(base, "cond-a", "approval-a", null)).not.toBe(null);
  expect(workflowConnectionProblem(base, "output-a", "approval-a", null)).not.toBe(null);
  const connected = connectWorkflowNodes(base, "cond-a", "approval-a", "yes");
  expect(officialProblem(connected)).toBe(null);
  expect(workflowConnectionProblem(connected, "cond-a", "output-a", "yes")).not.toBe(null);
  expect(workflowConnectionProblem(connected, "cond-a", "approval-a", "yes")).not.toBe(null);
  const loop = connectWorkflowNodes(connected, "approval-a", "cond-a", null);
  expect(officialProblem(loop)).toBe(null); expect(workflowGraphProblem(loop)).toBe(null);
  expect(JSON.stringify(base)).toBe(original);
  const ordered = { ...base, edges: [{ id: "output-a>approval-a:order", from: "output-a", to: "approval-a", type: "text", branch: null }] };
  expect(workflowGraphProblem(ordered)).toBe(null);
});

test("unknown fields and malformed branches block submission while retaining original data", () => {
  const graph: JsonObject = { nodes: [{ ...makeWorkflowNode("prompt", { x: 0, y: 0 }, "old"), fields: { text: "Keep this", title: "Unaccepted prior field" } }], edges: [], strokes: [] };
  const original = JSON.stringify(graph);
  expect(officialProblem(graph)?.kind).toBe("field"); expect(workflowGraphProblem(graph)?.includes("title")).toBe(true);
  expect(JSON.stringify(graph)).toBe(original);
  expect(workflowGraphProblem({ ...authoredGraph, edges: [{ id: "bad", from: "cond-a", to: "approval-a", type: "text", branch: "maybe" }] })).not.toBe(null);
});

test("authoring page saves newly added prompt and shape through the exact graph and original revision", async () => {
  const app = await open("./App.tsx", { width: 1400, height: 950, platform: "macos", colorScheme: "light" });
  await app.setViewport(1400, 950); await app.press("label:Empty authoring");
  await app.waitUntil(() => app.enabled("label:添加节点"), { timeout: 30_000 });
  await app.press("label:添加节点"); await app.type("label:内容", "Review release notes");
  expect(app.count("label:节点名称")).toBe(0);
  await app.press("label:新节点"); await app.press("text:shape"); await app.press("label:添加节点");
  await app.type("label:内容", "Release overview");
  expect(app.count("id:workflow-graph-problem")).toBe(0);
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  const request = proof(app);
  expect(request.method).toBe("saveWorkflowGraph"); expect(request.body.id).toBe("empty"); expect(request.body.baseRevision).toBe(7);
  expect(request.body.graph.nodes[0].fields).toEqual({ text: "Review release notes" });
  expect(request.body.graph.nodes[1].fields).toEqual({ text: "Release overview", shape: "rectangle", fill: "gray" });
  expect(app.enabled("label:保存")).toBe(false);
  await app.screenshot(`${screenshots}workflow-authoring-valid-light.png`);
}, 60_000);

test("authoring page saves a scheduled trigger with synchronized node and Cron timezone", async () => {
  const app = await open("./App.tsx", { width: 1400, height: 950, platform: "macos", colorScheme: "light" });
  await app.setViewport(1400, 950); await app.press("label:Empty authoring");
  await app.waitUntil(() => app.enabled("label:添加节点"), { timeout: 30_000 });
  await app.press("label:新节点"); await app.press("text:trigger"); await app.press("label:添加节点");
  await app.press("label:触发器"); await app.press("text:排程");
  await app.clear("label:时区"); await app.type("label:时区", "Asia/Shanghai");
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  const node = proof(app).body.graph.nodes[0];
  expect(node.fields).toEqual({ trigger: "schedule", timezone: "Asia/Shanghai" });
  expect(node.schedule).toEqual({ type: "cron", expression: "0 9 * * *", timeZone: "Asia/Shanghai" });
}, 60_000);

test("authoring page connects only a valid condition branch and refuses a duplicate before Host dispatch", async () => {
  const app = await open("./App.tsx", { width: 1400, height: 950, platform: "macos", colorScheme: "light" });
  await app.setViewport(1400, 950); await app.press("label:Conditional authoring");
  await app.waitUntil(() => app.enabled("label:添加节点"), { timeout: 30_000 }); await app.press("label:添加节点");
  await app.scroll("id:workflow-node-properties", 1000);
  await app.press("label:连线起点"); await app.press("text:Condition · cond-a");
  await app.scroll("id:workflow-node-properties", 1000);
  await app.press("label:连线终点"); await app.press("text:Approve release · approv");
  expect(app.enabled("id:workflow-connect")).toBe(false);
  await app.scroll("id:workflow-node-properties", 1000);
  await app.press("label:条件分支"); await app.press("text:Yes");
  await app.press("id:workflow-connect");
  expect(app.enabled("id:workflow-connect")).toBe(false); expect(proof(app).count).toBe(0);
  await app.screenshot(`${screenshots}workflow-authoring-branch-light.png`);
  await app.press("label:保存"); await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  expect(proof(app).body.graph.edges).toEqual([{ id: "cond-a.yes>approval-a:text", from: "cond-a", to: "approval-a", type: "text", branch: "yes" }]);
}, 60_000);

test("authoring page preserves refused fields and cannot add nodes to read only source", async () => {
  const app = await open("./App.tsx", { width: 800, height: 650, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 650); await app.press("label:Invalid fields preserved");
  await app.waitFor("id:workflow-graph-problem", { timeout: 30_000 });
  expect(app.enabled("label:保存")).toBe(false); expect(app.enabled("label:运行")).toBe(false);
  expect(app.texts().some(text => text.includes("不支持的字段 title"))).toBe(true);
  await app.screenshot(`${screenshots}workflow-authoring-invalid-dark.png`);
  await app.press("label:Read only source");
  await app.waitUntil(() => app.count("id:workflow-graph-problem") === 0, { timeout: 30_000 });
  expect(app.enabled("label:添加节点")).toBe(false); expect(proof(app).count).toBe(0);
}, 60_000);

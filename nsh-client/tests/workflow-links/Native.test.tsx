import { expect, open, test, type App } from "nsh/test";
import { WORKFLOW_PIN_KEY } from "../../src/features/workflows/pins";
import { linkGraph } from "./fixture";

const proof = (app: App) => JSON.parse(app.texts().find(text => text.startsWith("proof:"))!.slice(6));
const root = "/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/";

async function link(app: App, from: string, to: string, branch = "default") {
  const output = `id:workflow-connection-output-${from}-${branch}`;
  const source = app.layout(output)!;
  const destination = app.layout(`id:workflow-connection-input-${to}`)!;
  if (!source || !destination) throw new Error(`Port missing: ${output} -> ${to}`);
  const scale = proof(app).camera?.scale;
  if (typeof scale !== "number" || !Number.isFinite(scale) || scale <= 0) throw new Error("Exact canvas scale unavailable; no drag attempted");
  console.log(`port-proof:${JSON.stringify({ output, source, destination, scale, viewport: app.layout("id:workflow-canvas-viewport") })}`);
  await app.drag(output, { x: (destination.x + destination.width / 2 - source.x - source.width / 2) * scale, y: (destination.y + destination.height / 2 - source.y - source.height / 2) * scale });
}

async function snapshot(app: App, name: string) {
  console.log(`window-proof:${JSON.stringify({ name, state: app.window("main").state() })}`);
  await app.screenshot(`${root}${name}.png`);
}

test("native direct ports connect from default pan with independent condition branches and no camera movement", async () => {
  const app = await open("./CanvasApp.tsx", { width: 1200, height: 800, platform: "macos", colorScheme: "light" });
  await app.setViewport(1200, 800); await app.waitUntil(() => proof(app).camera.scale !== 1, { timeout: 30_000 });
  const before = proof(app);
  await link(app, "source", "branch"); await app.waitUntil(() => proof(app).edits === 1, { timeout: 30_000 });
  await link(app, "branch", "review", "yes"); await link(app, "branch", "notify", "no");
  expect(proof(app).edits).toBe(3); expect(proof(app).camera).toEqual(before.camera);
  expect(proof(app).graph.nodes).toEqual(linkGraph.nodes);
  expect(proof(app).graph.edges.map((edge: { branch: string | null }) => edge.branch)).toEqual([null, "yes", "no"]);
  await snapshot(app, "workflow-links-ports-light");
  await link(app, "source", "branch"); expect(proof(app).edits).toBe(3);
  expect(app.texts()).toContain("这两个节点已经连接。");
}, 60_000);

test("actual page saves direct link at original revision and local pin opens from roster after remount", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "macos", colorScheme: "light" });
  await app.setViewport(1200, 800); await app.press("label:Release routing");
  await app.waitUntil(() => app.enabled("id:workflow-pin"), { timeout: 30_000 }); await app.wait(300);
  await app.press("id:workflow-pin"); await app.waitUntil(() => proof(app).pins.includes("links"), { timeout: 30_000 });
  expect(JSON.parse(app.storage()[WORKFLOW_PIN_KEY])).toEqual(["links"]);
  await app.press("label:返回侧栏夹具"); await app.waitFor("id:workflow-roster-pin-links", { timeout: 30_000 });
  await snapshot(app, "workflow-pins-roster-light");
  await app.press("id:workflow-roster-pin-links"); await app.waitFor("id:workflow-pin", { timeout: 30_000 });
  expect(app.texts()).toContain("取消本机置顶");
  expect(proof(app).count).toBe(0); await app.wait(300);
  await app.press("id:workflow-toggle-minimap"); await snapshot(app, "workflow-links-page-before-drag-light");
  await link(app, "source", "branch"); await snapshot(app, "workflow-links-page-light"); expect(app.enabled("label:保存")).toBe(true);
  await app.press("label:撤销图编辑"); expect(app.enabled("label:保存")).toBe(true);
  await app.press("label:重做图编辑"); await app.press("label:保存");
  await app.waitUntil(() => proof(app).count === 1, { timeout: 30_000 });
  expect(proof(app).body.id).toBe("links"); expect(proof(app).body.baseRevision).toBe(31);
  expect(proof(app).body.graph.edges).toEqual([{ id: "source>branch:text", from: "source", to: "branch", type: "text", branch: null }]);
  expect(proof(app).count).toBe(1);
}, 60_000);

test("native minimap jumps without editing and readonly or Unknown block direct port admission", async () => {
  const canvas = await open("./CanvasApp.tsx", { width: 800, height: 800, platform: "macos", colorScheme: "dark" });
  await canvas.setViewport(800, 800); await canvas.waitUntil(() => proof(canvas).camera.scale !== 1, { timeout: 30_000 });
  await canvas.press("id:workflow-toggle-minimap");
  const before = proof(canvas);
  await canvas.press("id:workflow-minimap-hit-area", { position: { x: 120, y: 25 } });
  expect(proof(canvas).camera.scale).toBe(before.camera.scale);
  expect(proof(canvas).camera.x === before.camera.x && proof(canvas).camera.y === before.camera.y).toBe(false);
  expect(proof(canvas).edits).toBe(0); expect(proof(canvas).graph).toEqual(linkGraph);
  await snapshot(canvas, "workflow-minimap-dark");
  const app = await open("./App.tsx", { width: 800, height: 800, platform: "macos", colorScheme: "dark" });
  await app.setViewport(800, 800); await app.press("label:Read only routing");
  await app.waitUntil(() => app.enabled("id:workflow-pin"), { timeout: 30_000 });
  expect(app.enabled("id:workflow-connection-output-source-default")).toBe(false);
  await app.press("id:workflow-toggle-minimap"); await snapshot(app, "workflow-links-readonly-dark");
  await app.press("label:Unconfirmed routing"); await app.wait(300);
  await link(app, "source", "branch"); await app.press("label:保存");
  await app.waitUntil(() => proof(app).count === 1 && !app.enabled("label:保存"), { timeout: 30_000 });
  expect(app.enabled("id:workflow-connection-output-source-default")).toBe(false);
  expect(app.texts()).toContain("连线保存结果未知，未自动重试。");
  await app.press("id:workflow-toggle-minimap"); await snapshot(app, "workflow-links-unknown-dark");
  expect(proof(app).count).toBe(1);
}, 60_000);

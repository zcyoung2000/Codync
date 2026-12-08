import { expect, open, test } from "nsh/test";
import { object, type Json, type MutationResult } from "../../src/features/contracts";
import { parseRunDetail, parseRunPage, WorkflowRunsController } from "../../src/features/workflows/runs";
import { deferred, detail, summary, WorkflowFixtureClient } from "./fixture";

async function ready() {
  const client = new WorkflowFixtureClient(); const model = new WorkflowRunsController(client);
  model.observe("workflow-a", true); await model.refresh(); await model.select("workflow-a-run-30");
  return { client, model };
}

test("workflow run pages enforce the official descending composite cursor and detail owner", () => {
  expect(parseRunPage({ runs: [summary(30), summary(29)], hasMore: true }).runs.length).toBe(2);
  for (const page of [{ runs: [summary(29), summary(30)], hasMore: false }, { runs: [summary(30), summary(30)], hasMore: false }, { runs: [], hasMore: true }, { runs: [summary(30)], hasMore: "true" }]) expect(() => parseRunPage(page)).toThrow();
  expect(() => parseRunPage({ runs: [summary(30)], hasMore: false }, { id: "workflow-a-run-30", startedAt: Number(summary(30).startedAt) })).toThrow();
  expect(parseRunDetail(detail(), "workflow-a", "workflow-a-run-30").steps[0].id).toBe("workflow-a-run-30-step");
  expect(() => parseRunDetail(detail(), "workflow-b", "workflow-a-run-30")).toThrow();
  expect(() => parseRunDetail(detail(), "workflow-a", "other-run")).toThrow();
});

test("older workflow runs use exact official fields and failed pages preserve the loaded detail", async () => {
  const { client, model } = await ready();
  await model.loadOlder();
  expect(model.runs.length).toBe(30); expect(model.hasMore).toBe(false);
  expect(client.reads[2]).toEqual({ method: "workflowRuns", body: { id: "workflow-a", limit: 20, before: { startedAt: summary(11).startedAt, id: "workflow-a-run-11" } } });
  const heldDetail = model.detail;
  client.reader = async () => { throw new Error("offline fixture page"); };
  await model.refresh(); expect(model.runs.length).toBe(30); expect(model.detail).toBe(heldDetail); expect(model.error).toBe("offline fixture page");
  model.dispose();
});

test("late detail and older pages cannot cross a workflow round trip or a disconnect", async () => {
  const { client, model } = await ready();
  const lateDetail = deferred<Json>(); client.reader = async () => lateDetail.promise;
  const pendingDetail = model.select("workflow-a-run-29");
  model.observe("workflow-b", true); model.observe("workflow-a", true);
  client.reader = null; await model.refresh(); await model.select("workflow-a-run-30");
  lateDetail.resolve(detail(29)); await pendingDetail;
  expect(model.detail?.id).toBe("workflow-a-run-30");
  const oldPage = deferred<Json>(); client.reader = async () => oldPage.promise;
  const pendingPage = model.loadOlder(); model.observe("workflow-a", false);
  oldPage.resolve({ runs: [summary(10)], hasMore: false }); await pendingPage;
  expect(model.runs).toEqual([]); expect(model.detail).toBe(null); expect(model.loadingOlder).toBe(false);
  model.dispose();
});

test("wrong detail owner and unlisted run IDs cannot admit workflow mutations", async () => {
  const { client, model } = await ready();
  const count = client.reads.length; await model.select("unlisted"); expect(client.reads.length).toBe(count);
  client.reader = async () => ({ run: { ...object(detail().run), workflowId: "workflow-b" } });
  await model.refreshDetail();
  expect(model.detailError).toContain("不属于"); expect(model.canAct("stopWorkflowRun")).toBe(false);
  await model.act("stopWorkflowRun"); expect(client.mutations).toEqual([]);
  model.dispose();
});

test("action preflight rejects changed steps and selection before dispatch", async () => {
  const { client, model } = await ready();
  client.reader = async () => ({ run: { ...object(detail().run), status: "done" } });
  await model.act("decideWorkflowStep", "workflow-a-run-30-step", true);
  expect(client.mutations).toEqual([]); expect(model.attempts()[0].state).toBe("refused"); expect(model.detail?.status).toBe("done");
  client.reader = null; await model.refreshDetail();
  const gate = deferred<Json>(); client.reader = async () => gate.promise;
  const pending = model.act("stopWorkflowRun"); model.observe("workflow-b", true);
  gate.resolve(detail()); await pending;
  expect(client.mutations).toEqual([]); expect(model.detail).toBe(null);
  model.dispose();
});

test("approval accepted receipts never optimistically complete the run or permit the opposite decision", async () => {
  const { client, model } = await ready();
  await model.act("decideWorkflowStep", "workflow-a-run-30-step", true);
  expect(client.mutations).toEqual([{ method: "decideWorkflowStep", body: { stepId: "workflow-a-run-30-step", approved: true } }]);
  expect(model.detail?.status).toBe("approval"); expect(model.attempts()[0].state).toBe("accepted");
  expect(model.canAct("decideWorkflowStep", "workflow-a-run-30-step")).toBe(false);
  await model.refreshDetail(); await model.act("decideWorkflowStep", "workflow-a-run-30-step", false);
  expect(client.mutations.length).toBe(1);
  model.dispose();
});

test("unknown and thrown-after-dispatch outcomes survive remount without replay or refresh reconciliation", async () => {
  for (const throws of [false, true]) {
    const { client, model } = await ready();
    client.nextOutcome = "unknown";
    if (throws) client.mutator = async () => { throw new Error("lost after dispatch"); };
    await model.act("stopWorkflowRun"); model.dispose();
    const reopened = new WorkflowRunsController(client); reopened.observe("workflow-a", true); await reopened.refresh(); await reopened.select("workflow-a-run-30");
    expect(reopened.unknown()).toBe(true); expect(reopened.attempts()[0].state).toBe("unknown");
    await reopened.act("decideWorkflowStep", "workflow-a-run-30-step", false); await reopened.refreshDetail();
    expect(reopened.unknown()).toBe(true); expect(client.mutations.length).toBe(1);
    reopened.dispose();
  }
});

test("late terminal receipt stays with its original run and malformed success is Unknown", async () => {
  const { client, model } = await ready();
  const receipt = deferred<MutationResult>(); const admitted = deferred<void>(); client.mutator = async () => { admitted.resolve(); return receipt.promise; };
  const pending = model.act("stopWorkflowRun");
  await admitted.promise;
  expect(client.mutations.length).toBe(1);
  model.observe("workflow-b", true); await model.refresh(); await model.select("workflow-b-run-30");
  receipt.resolve({ id: "original", method: "stopWorkflowRun", target: { runId: "workflow-a-run-30" }, outcome: "succeeded", message: "accepted", evidence: { kind: "accepted" } }); await pending;
  expect(model.detail?.workflowId).toBe("workflow-b"); expect(model.attempts()).toEqual([]);
  model.observe("workflow-a", true); await model.refresh(); await model.select("workflow-a-run-30");
  expect(model.attempts()[0].result?.id).toBe("original"); model.dispose();
  const second = await ready(); second.client.mutator = async () => ({ id: "no-evidence", outcome: "succeeded", message: "HTTP 200" });
  await second.model.act("stopWorkflowRun"); expect(second.model.unknown()).toBe(true); second.model.dispose();
});

test("retry sends only the actual failed step and stop is disabled on terminal runs", async () => {
  const { client, model } = await ready(); await model.select("workflow-a-run-29");
  expect(model.canAct("stopWorkflowRun")).toBe(false); await model.act("stopWorkflowRun");
  await model.act("retryWorkflowStep", "workflow-a-run-29-step");
  expect(client.mutations).toEqual([{ method: "retryWorkflowStep", body: { stepId: "workflow-a-run-29-step" } }]);
  expect(model.detail?.status).toBe("failed"); expect(model.attempts()[0].state).toBe("accepted"); model.dispose();
});

test("actual Workflow page paginates, separates step content and retains accepted identity in light and narrow dark", async () => {
  const app = await open("./App.tsx", { width: 1180, height: 800, colorScheme: "light" });
  await app.press("label:Review pipeline"); await app.press("text:运行记录");
  await app.waitFor("id:workflow-run-workflow-a-run-30", { timeout: 30_000 });
  await app.press("id:workflow-runs-older"); await app.waitFor("text:30 条已加载 · 刷新重新读取最新一页", { timeout: 30_000 });
  await app.press("id:workflow-run-workflow-a-run-30"); await app.waitFor("id:workflow-approve-workflow-a-run-30-step", { timeout: 30_000 });
  expect(app.texts()).toContain("输入"); expect(app.texts()).toContain("输出"); expect(app.texts()).toContain("Host 已截断此步骤内容；这里显示的不是完整输出。");
  await app.press("id:workflow-approve-workflow-a-run-30-step");
  await app.waitFor("text:批准工作流步骤请求已受理；后续结果以 Host 实际状态为准。", { timeout: 30_000 });
  expect(app.enabled("id:workflow-reject-workflow-a-run-30-step")).toBe(false);
  expect(app.texts()).toContain('commands:[{"method":"decideWorkflowStep","body":{"stepId":"workflow-a-run-30-step","approved":true}}]');
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-light.png");
  await app.setViewport(800, 560); await app.setColorScheme("dark");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-dark-narrow.png");
  await app.press("label:Other pipeline"); await app.waitFor("id:workflow-run-workflow-b-run-30", { timeout: 30_000 });
  expect(app.count("id:workflow-run-stop")).toBe(0);
}, 60_000);

test("actual Workflow page keeps Unknown across unmount and blocks conflicting decisions", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 740, colorScheme: "light" });
  await app.press("label:下次结果未知"); await app.press("label:Review pipeline"); await app.press("text:运行记录");
  await app.press("id:workflow-run-workflow-a-run-30"); await app.waitFor("id:workflow-run-stop", { timeout: 30_000 });
  await app.press("id:workflow-run-stop"); await app.waitFor("text:隔离 fixture：原操作结果未确认。", { timeout: 30_000 });
  await app.press("label:切换页面挂载"); await app.press("label:切换页面挂载");
  await app.press("label:Review pipeline"); await app.press("text:运行记录"); await app.press("id:workflow-run-workflow-a-run-30");
  await app.waitFor("id:workflow-approve-workflow-a-run-30-step", { timeout: 30_000 });
  expect(app.enabled("id:workflow-approve-workflow-a-run-30-step")).toBe(false);
  expect(app.enabled("id:workflow-run-stop")).toBe(false);
  expect(app.texts()).toContain('commands:[{"method":"stopWorkflowRun","body":{"runId":"workflow-a-run-30"}}]');
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-unknown.png");
}, 60_000);

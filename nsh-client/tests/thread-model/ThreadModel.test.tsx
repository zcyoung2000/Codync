import { expect, open, test } from "nsh/test";
import { createStore } from "../../src/app/store";
import { acceptedThreadModel, botScoped, mutationScope, mutationTarget } from "../../src/app/protocol";
import { object } from "../../src/features/contracts";
import { parseThreadModel, selectedThreadModel, threadModelChoices, threadModelOptions, threadModelRequest } from "../../src/features/chat/thread-model";
import { catalog, ModelFixtureSession } from "./fixture";

test("selected model schema preserves null and string maps with exact native UTF-8 budgets", () => {
  expect(parseThreadModel({ id: null, options: {} })).toEqual({ id: null, options: {} });
  expect(parseThreadModel({ id: "é".repeat(100), options: { effort: "x".repeat(200) } }).id).toBe("é".repeat(100));
  for (const invalid of [{ id: "é".repeat(101), options: {} }, { id: null, options: { effort: false } }, { id: null, options: { "": "x" } }, { id: null, options: {}, backend: "other" }, { options: {} }, { id: null, options: [] }, { id: "x\n", options: {} }, { id: null, options: Object.fromEntries(Array.from({ length: 101 }, (_, index) => [String(index), "x"])) }]) expect(() => parseThreadModel(invalid)).toThrow();
});

test("the selected owner/task/thread, permission, source and explicit model are all required", () => {
  const native = new ModelFixtureSession(); const store = createStore(native);
  try {
    const current = selectedThreadModel(store, "owner", "task");
    expect(current?.backend).toBe("fixture-agent");
    expect(current?.loginProfile).toBe("work-profile");
    expect(selectedThreadModel(store, "other", "task")).toBe(null);
    expect(selectedThreadModel(store, "owner", "other")).toBe(null);
    native.task.talk = false; store.tick(); expect(selectedThreadModel(store, "owner", "task")).toBe(null);
    native.task.talk = true; native.task.source = { kind: "routine" }; store.tick(); expect(selectedThreadModel(store, "owner", "task")).toBe(null);
    delete native.task.source; native.task.thread = "replacement"; store.tick(); expect(selectedThreadModel(store, "owner", "task")).toBe(null);
    native.task.thread = "thread"; delete native.task.model; store.tick(); expect(selectedThreadModel(store, "owner", "task")).toBe(null);
  } finally { store.close(); }
});

test("model-specific catalog settings and default/custom IDs do not use unrelated global options", () => {
  expect(threadModelChoices(catalog, "default").some(item => item.value === "model:default")).toBe(true);
  expect(threadModelChoices(catalog, null)[0].value).toBe("default");
  expect(threadModelOptions(catalog, "focused").map(option => option.id)).toEqual(["effort"]);
  expect(threadModelOptions(catalog, null)).toEqual([]);
  expect(threadModelOptions(catalog, "unlisted")).toEqual([]);
  expect(acceptedThreadModel({ agentChanged: false, loginChanged: false }, { kind: "accepted" })).toBe(true);
  expect(acceptedThreadModel({ agentChanged: false, loginChanged: false }, { kind: "canonical" })).toBe(false);
});

test("model actions share the owner lock and capture the exact immutable requested model", () => {
  const request = { botId: "owner", taskId: "task", model: { id: "focused", options: { effort: "high" } } };
  expect(botScoped("setThreadModel", request)).toBe(true);
  expect(mutationScope("setThreadModel", request)).toBe(mutationScope("updateBot", { id: "owner" }));
  const captured = mutationTarget(request, "setThreadModel"); request.model.options.effort = "low";
  expect(object(object(captured.model).options).effort).toBe("high");
  expect(mutationTarget(request).model).toBe(undefined);
});

test("late accepted receipt keeps its original selected thread and never rewrites the work projection", async () => {
  const native = new ModelFixtureSession(); native.hold = true; const store = createStore(native);
  try {
    const context = selectedThreadModel(store, "owner", "task")!;
    const body = threadModelRequest(context, "focused", '{"effort":"high"}');
    const pending = store.feature.mutate("setThreadModel", body, "切换线程模型");
    expect(native.acks.length).toBe(0); expect(native.calls.length).toBe(1);
    expect(native.calls[0].body).toEqual({ botId: "owner", taskId: "task", model: { id: "focused", options: { effort: "high" } } });
    object(body.model).id = "mutated-after-admission";
    native.selected = { botId: "owner", taskId: "other", threadId: "other-thread" }; native.generation = "2";
    native.finish("1"); store.tick();
    const result = await pending;
    expect(result.outcome).toBe("succeeded"); expect(object(result.evidence).kind).toBe("accepted");
    expect(result.message).toBe("切换线程模型请求已受理；执行结果以 Host 后续状态为准。");
    expect(native.acks).toEqual(["1"]);
    expect(object(native.task.model).id).toBe("balanced"); expect(native.calls.length).toBe(1);
  } finally { store.close(); }
}, 30_000);

for (const mode of ["forged", "malformed", "unknown"] as const) test(`${mode} model outcome stays Unknown without ACK or automatic replay across selection changes`, async () => {
  const native = new ModelFixtureSession(); native.forgedModel = mode === "forged"; native.malformedValue = mode === "malformed"; if (mode === "unknown") native.outcome = "unknown";
  const store = createStore(native);
  try {
    const request = threadModelRequest(selectedThreadModel(store, "owner", "task")!, "focused", "{}");
    const first = await store.feature.mutate("setThreadModel", request, "切换线程模型");
    expect(first.outcome).toBe("unknown");
    native.selected = null; native.generation = "2"; store.tick();
    const blocked = await store.feature.mutate("updateBot", { id: "owner", name: "Another explicit action" }, "修改 Bot");
    expect(blocked.id).toBe(first.id); expect(native.calls.length).toBe(1); expect(native.acks).toEqual([]);
    expect(Object.keys(native.results)).toEqual([first.id]);
  } finally { store.close(); }
}, 30_000);

test("thread menu model and option controls reach the actual store and render accepted light/dark states", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 760, colorScheme: "light" });
  await app.press("label:工作操作 验收选中线程的模型设置"); await app.press("text:线程模型与选项…");
  await app.waitFor("text:Host 当前模型：balanced · fixture-agent", { timeout: 30_000 });
  await app.press("label:线程模型"); await app.press("text:Focused model");
  await app.press("label:推理强度"); await app.press("text:High");
  await app.press("id:thread-model-apply");
  await app.waitFor("text:切换线程模型请求已受理；执行结果以 Host 后续状态为准。", { timeout: 30_000 });
  expect(app.enabled("id:thread-model-apply")).toBe(false);
  expect(app.texts()).toContain("Host 当前模型：balanced · fixture-agent");
  expect(app.texts()).not.toContain("错误的全局选项");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-light.png");
  await app.setViewport(800, 560); await app.setColorScheme("dark");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-dark-narrow.png");
  await app.press("id:thread-model-close");
  expect(app.count("id:thread-model-apply")).toBe(0);
  expect(app.texts()).toContain('[{"botId":"owner","taskId":"task","model":{"id":"focused","options":{"effort":"high"}}}]');
}, 60_000);

test("closing and reopening the real model controls does not clear Unknown or enable resubmission", async () => {
  const app = await open("./App.tsx", { width: 800, height: 560, colorScheme: "dark" });
  await app.setViewport(800, 560);
  await app.press("label:下次回执为 Unknown");
  await app.press("label:工作操作 验收选中线程的模型设置"); await app.press("text:线程模型与选项…");
  await app.waitFor("text:Host 当前模型：balanced · fixture-agent", { timeout: 30_000 });
  await app.press("label:线程模型"); await app.press("text:Agent 默认模型");
  await app.press("id:thread-model-apply");
  await app.waitFor("text:隔离 fixture：原模型请求结果未确认。", { timeout: 30_000 });
  expect(app.enabled("id:thread-model-apply")).toBe(false);
  await app.press("id:thread-model-close");
  expect(app.texts()).toContain('[{"botId":"owner","taskId":"task","model":{"id":null,"options":{}}}]');
  await app.press("label:工作操作 验收选中线程的模型设置"); await app.press("text:线程模型与选项…");
  await app.waitFor("text:原请求保留且该 Bot 继续锁定。刷新、关闭窗口或切换线程都不会确认成功或重发。", { timeout: 30_000 });
  expect(app.enabled("id:thread-model-apply")).toBe(false);
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-unknown.png");
  await app.press("id:thread-model-close");
  expect(app.texts()).toContain('[{"botId":"owner","taskId":"task","model":{"id":null,"options":{}}}]');
}, 60_000);

test("custom model controls validate the full string-map before an explicit request", async () => {
  const app = await open("./App.tsx", { width: 800, height: 560, colorScheme: "dark" });
  await app.setViewport(800, 560);
  await app.press("label:工作操作 验收选中线程的模型设置"); await app.press("text:线程模型与选项…");
  await app.waitFor("text:Host 当前模型：balanced · fixture-agent", { timeout: 30_000 });
  await app.press("label:线程模型"); await app.press("text:自定义模型 ID…");
  await app.scroll("id:thread-model-fields", 180);
  await app.clear("id:thread-model-id"); await app.type("id:thread-model-id", "custom/model-123");
  expect(app.value("id:thread-model-id")).toBe("custom/model-123");
  await app.waitFor("text:待提交模型：custom/model-123", { timeout: 30_000 });
  await app.scroll("id:thread-model-fields", 300);
  await app.press("id:thread-model-advanced");
  await app.scroll("id:thread-model-fields", 300);
  await app.clear("id:thread-model-options"); await app.type("id:thread-model-options", '{"effort":false}');
  expect(app.enabled("id:thread-model-apply")).toBe(false);
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-custom-narrow.png");
  await app.clear("id:thread-model-options"); await app.type("id:thread-model-options", '{"effort":"deep"}');
  await app.press("id:thread-model-apply");
  await app.waitFor("text:切换线程模型请求已受理；执行结果以 Host 后续状态为准。", { timeout: 30_000 });
  await app.press("id:thread-model-close");
  expect(app.texts()).toContain('[{"botId":"owner","taskId":"task","model":{"id":"custom/model-123","options":{"effort":"deep"}}}]');
}, 60_000);

test("model controls refuse a missing threadModel capability even when threadAgent is true", async () => {
  const app = await open("./App.tsx");
  await app.press("label:Host 未支持模型切换");
  await app.press("label:工作操作 验收选中线程的模型设置"); await app.press("text:线程模型与选项…");
  await app.waitFor("text:Host 尚未明确支持线程模型切换，本次不能提交。", { timeout: 30_000 });
  expect(app.enabled("id:thread-model-apply")).toBe(false);
  await app.press("id:thread-model-close");
  expect(app.texts()).toContain("[]");
}, 60_000);

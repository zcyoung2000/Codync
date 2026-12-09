import { expect, open, test } from "nsh/test";
import { object } from "../../src/features/contracts";
import { createUsageProviderList, usageHasNoReading, usageOutOfDate, usageResetLine, usageWindowTitle } from "../../src/features/settings/usage-model";
import { followUpLine } from "../../src/features/routines/follow-up";

test("Routine follow-ups distinguish due, same-day, and another-day times", () => {
  const now = Date.UTC(2026, 10, 14, 15, 0);
  expect(followUpLine(now - 1, "en-GB", "UTC", now, "en")).toBe("Follow-up due now");
  expect(followUpLine(now + 20 * 60_000, "en-GB", "UTC", now, "en")).toBe("Follow-up at 15:20");
  const tomorrow = now + 24 * 3_600_000;
  expect(followUpLine(tomorrow, "zh-Hant", "UTC", now, "zh")).toBe(`${new Date(tomorrow).toLocaleString("zh-Hant", { timeZone: "UTC", dateStyle: "medium", timeStyle: "short" })} 跟进`);
  expect(followUpLine(now, "zh-CN", "UTC", now, "zh")).toBe("即将跟进");
});

test("Usage uses official window labels instead of wire IDs", () => {
  expect(usageWindowTitle({ id: "session-limit", label: "5-hour", name: "old alias" })).toBe("会话");
  expect(usageWindowTitle({ id: "model-limit", label: "Weekly · Opus" })).toBe("Opus");
  expect(usageWindowTitle({ id: "weekly-limit", label: "Weekly" })).toBe("Weekly");
  expect(usageWindowTitle({ id: "balance", label: "Credits", text: "$8" })).toBe("Credits");
  expect(usageWindowTitle({ id: "legacy", name: "Daily" })).toBe("Daily");
});

test("Usage marks failed checks only when a login has retained readings", () => {
  const windows = [{ id: "weekly", label: "Weekly", percent: 40 }];
  expect(usageOutOfDate({ windows, failedAt: 0 })).toBe(true);
  expect(usageOutOfDate({ windows, failedAt: 123 })).toBe(true);
  expect(usageOutOfDate({ windows, failedAt: null })).toBe(false);
  expect(usageOutOfDate({ windows })).toBe(false);
  expect(usageOutOfDate({ windows: [], failedAt: 123 })).toBe(false);
  expect(usageOutOfDate({ windows, failedAt: "invalid" })).toBe(false);
});

test("Usage reset countdown prefers the timestamp and keeps the official duration boundaries", () => {
  const now = new Date(Date.UTC(2026, 8, 25, 10));
  const window = { resetsAt: now.getTime() + 12_000_000, resetsText: "tomorrow" };
  expect(usageResetLine(window, "en", "UTC", now)).toBe("resets in 3h 20m");
  expect(usageResetLine(window, "zh", "UTC", now)).toBe("3小时20分后重置");
  expect(usageResetLine({ resetsAt: now.getTime() + 48 * 3_600_000 }, "en", "UTC", now)).toBe("resets in 2d");
  expect(usageResetLine({ resetsAt: now.getTime() - 1 }, "zh", "UTC", now)).toBe("0分后重置");
});

test("Usage reset text uses its named zone, local zone and the official day or year rollover", () => {
  const now = new Date(Date.UTC(2026, 8, 25, 10));
  expect(usageResetLine({ resetsText: "Sep 26 at 12pm (Asia/Taipei)" }, "en", "UTC", now)).toBe("resets in 18h 0m");
  expect(usageResetLine({ resetsText: "7:30pm (Asia/Taipei)" }, "en", "UTC", now)).toBe("resets in 1h 30m");
  expect(usageResetLine({ resetsText: "9am" }, "en", "UTC", now)).toBe("resets in 23h 0m");
  expect(usageResetLine({ resetsText: "7:30pm" }, "en", "Asia/Taipei", now)).toBe("resets in 1h 30m");
  expect(usageResetLine({ resetsText: "Jan 1 at 12pm (UTC)" }, "en", "UTC", new Date(Date.UTC(2026, 11, 31, 10)))).toBe("resets in 26h 0m");
});

test("Usage reset text preserves unparsed Host descriptions without inventing a date", () => {
  const now = new Date(Date.UTC(2026, 8, 25, 10));
  expect(usageResetLine({ resetsText: "after next billing cycle (UTC)" }, "en", "UTC", now)).toBe("resets after next billing cycle");
  expect(usageResetLine({ resetsText: "after next billing cycle" }, "zh", "UTC", now)).toBe("重置于 after next billing cycle");
  expect(usageResetLine({ resetsAt: 0, resetsText: "12pm (UTC)" }, "en", "UTC", now)).toBe("resets in 2h 0m");
  expect(usageResetLine({}, "en", "UTC", now)).toBe(null);
});

test("Usage readings follow services order without inventing or hiding provider membership", () => {
  const providers = createUsageProviderList();
  expect(providers({ providers: [{ id: "alpha" }, { id: "beta" }, { id: "legacy" }], services: [{ id: "beta", shown: false }, { id: "unread", shown: true }, { id: "alpha", shown: true }] }).map(provider => provider.id)).toEqual(["beta", "alpha", "legacy"]);
  expect(providers({ providers: [{ id: "beta" }, { id: "alpha" }], services: [{ id: "alpha" }, { id: "beta" }] }).map(provider => provider.id)).toEqual(["alpha", "beta"]);
});

test("Usage retains first-seen order for unlisted providers and replaces their readings", () => {
  const providers = createUsageProviderList();
  providers({ providers: [{ id: "alpha", windows: [{ percent: 10 }] }, { id: "beta" }] });
  expect(providers({ providers: [{ id: "beta" }, { id: "alpha", windows: [{ percent: 20 }] }, { id: "gamma" }] })).toEqual([{ id: "alpha", windows: [{ percent: 20 }] }, { id: "beta" }, { id: "gamma" }]);
  expect(providers({ providers: [{ id: "beta" }] }).map(provider => provider.id)).toEqual(["beta"]);
  expect(providers({ providers: [{ id: "beta" }, { id: "alpha" }] }).map(provider => provider.id)).toEqual(["alpha", "beta"]);
});

test("Usage clears first-seen ordering when the read state is cleared", () => {
  const providers = createUsageProviderList();
  providers({ providers: [{ id: "alpha" }, { id: "beta" }] });
  expect(providers({ providers: [] })).toEqual([]);
  expect(providers(null)).toEqual([]);
  expect(providers({ providers: [{ id: "beta" }, { id: "alpha" }] }).map(provider => provider.id)).toEqual(["beta", "alpha"]);
});

test("Usage chooser marks shown services without readings across all login profiles", () => {
  const usage = object({ providers: [
    { id: "default-reading", windows: [{ id: "one", percent: 10 }] },
    { id: "profile-reading", windows: [], loginProfiles: [{ id: "work", windows: [{ id: "two", percent: 20 }] }] },
    { id: "empty", windows: [], loginProfiles: [{ id: "work", windows: [] }] },
  ] });
  expect(usageHasNoReading({ id: "missing", shown: true }, usage)).toBe(true);
  expect(usageHasNoReading({ id: "empty", shown: true }, usage)).toBe(true);
  expect(usageHasNoReading({ id: "default-reading", shown: true }, usage)).toBe(false);
  expect(usageHasNoReading({ id: "profile-reading", shown: true }, usage)).toBe(false);
  expect(usageHasNoReading({ id: "missing", shown: false }, usage)).toBe(false);
});

test("Routine editor submits previewed triggers and a numeric bounded timeout", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.waitUntil(() => app.texts().includes("检查构建"), { timeout: 5_000 });
  await app.waitFor("text:即将跟进");
  await app.press("label:新建 Routine…");
  await app.waitFor("text:隔离 fixture 排程预览");
  await app.type("label:名称", "Morning review");
  await app.type("label:任务指令", "Review the notes");
  await app.press("label:保存");
  await app.waitUntil(() => app.texts().some(text => text.includes('"method":"saveRoutine"')), { timeout: 5_000 });
  const request = JSON.parse(app.texts().find(text => text.startsWith("request:"))!.slice(8));
  expect(request.method).toBe("saveRoutine");
  expect(request.body.triggers).toEqual([{ type: "cron", expression: "0 9 * * *", timeZone: "UTC" }]);
  expect(request.body.timeoutSeconds).toBe(3600);
  expect(request.body.botId).toBe("fixture-bot");
  expect("schedule" in request.body).toBe(false);
}, 30_000);

test("Routine listing refreshes background changes without a manual refresh or mutation", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.waitUntil(() => app.texts().includes("检查构建"), { timeout: 5_000 });
  await app.press("label:模拟后台跟进变更");
  await app.waitFor("text:后台新增的跟进内容");
  expect(app.texts()).not.toContain("检查构建");
  expect(app.texts()).toContain("request:{}");
}, 30_000);

test("Routine editor keeps Bot-defined interval triggers instead of offering unsupported schedule kinds", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.press("label:模拟已有 interval Routine");
  await app.press("label:刷新");
  await app.waitFor("text:Existing interval");
  await app.press("label:编辑…");
  await app.waitFor("text:保留 Bot 的每 30 分钟排程");
  expect(app.texts()).toContain("由 Bot 设置");
  expect(app.texts()).not.toContain("固定间隔");
  expect(app.texts()).not.toContain("一次性");
}, 30_000);

test("Routine initial-load retry recovers the Host schedule and retains entered text", async () => {
  const app = await open("./RoutineRecoveryFixture.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.press("label:新建 Routine…");
  await app.waitUntil(() => app.texts().includes("Error: fixture：首次排程读取失败"), { timeout: 5_000 });
  await app.type("label:名称", "Recovered routine");
  await app.type("label:任务指令", "Retain these instructions");
  expect(app.texts()).not.toContain("触发方式");
  expect(app.texts()).toContain("request:{}");
  await app.press("label:重试加载排程");
  await app.waitFor("text:隔离 fixture 排程预览");
  await app.press("label:保存");
  await app.waitUntil(() => app.texts().some(text => text.includes('"method":"saveRoutine"')), { timeout: 5_000 });
  const request = JSON.parse(app.texts().find(text => text.startsWith("request:"))!.slice(8));
  expect(request.body.name).toBe("Recovered routine");
  expect(request.body.instruction).toBe("Retain these instructions");
  expect(request.body.triggers).toEqual([{ type: "cron", expression: "0 17 * * *", timeZone: "UTC" }]);
}, 30_000);

test("Extensions tabs open the custom connector form and preserve its official payload", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.press("label:展示 extensions");
  await app.press("text:Connectors");
  await app.press("label:添加 Connector…");
  await app.type("label:名称", "Fixture connector");
  await app.type("label:启动命令", "fixture-server --stdio");
  await app.press("label:安装");
  await app.waitUntil(() => app.texts().some(text => text.includes('"method":"installConnector"')), { timeout: 5_000 });
  const request = JSON.parse(app.texts().find(text => text.startsWith("request:"))!.slice(8));
  expect(request.method).toBe("installConnector");
  expect(request.body.name).toBe("Fixture connector");
  expect(request.body.command).toBe("fixture-server --stdio");
}, 30_000);

test("Usage shows both default and named login readings", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1200, height: 800, platform: "macos" });
  await app.press("label:展示 usage");
  await app.waitFor("text:Work");
  expect(app.texts()).toContain("24%");
  expect(app.texts()).toContain("42%");
  expect(app.texts()).toContain("默认身份");
  expect(app.texts()).toContain("会话");
  expect(app.texts()).toContain("Opus");
}, 30_000);

test("Workflow prompt fields save the official text key and base revision", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1400, height: 900, platform: "macos" });
  await app.press("label:展示 workflows");
  await app.waitFor("text:Review");
  await app.press("label:Review");
  await app.press("id:workflow-canvas-edit-prompt-a");
  await app.clear("label:内容");
  await app.type("label:内容", "Updated prompt");
  await app.press("label:保存");
  const request = JSON.parse(app.texts().find(text => text.startsWith("request:"))!.slice(8));
  expect(request.method).toBe("saveWorkflowGraph");
  expect(request.body.baseRevision).toBe(7);
  expect(request.body.graph.nodes[0].fields.text).toBe("Updated prompt");
  expect("prompt" in request.body.graph.nodes[0].fields).toBe(false);
}, 30_000);

test("Workflow graph undo and redo preserve the actual field editor value", async () => {
  const app = await open("./DomainFixture.tsx", { width: 1400, height: 900, platform: "macos" });
  await app.press("label:展示 workflows");
  await app.press("label:Review");
  await app.press("id:workflow-canvas-edit-prompt-a");
  await app.clear("label:内容");
  await app.type("label:内容", "New prompt");
  await app.press("label:撤销图编辑");
  expect(app.value("label:内容")).not.toBe("New prompt");
  await app.press("label:重做图编辑");
  expect(app.value("label:内容")).toBe("New prompt");
}, 30_000);

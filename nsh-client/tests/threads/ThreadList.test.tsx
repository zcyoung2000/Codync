import { expect, open, test } from "nsh/test";
import { collectThreads, threadSections, threadStatus, type ThreadFilter, type ThreadGrouping, type ThreadOrder } from "../../src/features/chat/thread-list";
import type { JsonObject } from "../../src/features/contracts";

const bots: JsonObject[] = [
  { id: "a", name: "Research", config: { work: [
    { id: "same", title: "Running", thread: "live-a", status: "working", createdAt: 10 },
    { id: "wait", title: "Waiting", thread: null, status: "waiting", createdAt: 40 },
    { id: "needs", title: "Review", thread: "needs", status: "needsYou", createdAt: 5 },
    { id: "done", title: "Completed", thread: "done", status: "done", createdAt: 50 },
  ] } },
  { id: "b", name: "Writing", config: { work: [{ id: "same", title: "Other owner", thread: "live-b", status: "stopped", createdAt: 20 }] } },
];
const options = (filter: ThreadFilter = "all", grouping: ThreadGrouping = "bot", order: ThreadOrder = "status") => ({ query: "", filter, grouping, order });

test("thread collection keeps owner identity, current canonical rows and unstarted work", () => {
  const rows = collectThreads(bots, [{ botId: "a", id: "same", title: "stale", thread: "wrong" }, { botId: "missing", id: "ghost", thread: "ghost" }, { botId: "b", id: "older", title: "Old", thread: "old", status: "failed" }]);
  expect(rows.length).toBe(6);
  expect(rows.filter(row => row.task.id === "same").map(row => row.task.thread)).toEqual(["live-a", "live-b"]);
  expect(rows.find(row => row.task.id === "wait")?.task.thread).toBe(null);
  expect(rows.some(row => row.task.title === "stale" || row.task.id === "ghost")).toBe(false);
});

test("official work states drive active and ended filters without fabricating unknown status", () => {
  const rows = collectThreads(bots, []);
  expect(threadSections(rows, options("active")).flatMap(section => section.rows.map(row => row.task.id))).toEqual(["needs", "same", "wait"]);
  expect(threadSections(rows, options("ended")).flatMap(section => section.rows.map(row => row.task.id))).toEqual(["done", "same"]);
  expect(threadStatus({ status: "__proto__" })).toBe("状态未知");
  expect(threadStatus({ status: "nextVersion" })).toBe("状态未知");
});

test("needsYou stays separate, owner groups keep roster order and ungrouped creation sort is stable", () => {
  const rows = collectThreads(bots, []);
  expect(threadSections(rows, options()).map(section => section.key)).toEqual(["needsYou", "bot:a", "bot:b"]);
  expect(threadSections(rows, options()).find(section => section.key === "bot:a")?.rows.map(row => row.task.id)).toEqual(["same", "wait", "done"]);
  expect(threadSections(rows, options("all", "none", "created")).find(section => section.key === "recent")?.rows.map(row => row.task.id)).toEqual(["done", "wait", "same", "same"]);
  expect(threadSections(rows, { ...options(), query: " WRITING " }).flatMap(section => section.rows).length).toBe(1);
});

test("equal status and creation times preserve roster and Host work order", () => {
  const ordered: JsonObject[] = [
    { id: "z-owner", name: "Later alphabetically", config: { work: [
      { id: "z-task", title: "First from Host", status: "working", createdAt: 10 },
      { id: "a-task", title: "Second from Host", status: "working", createdAt: 10 },
    ] } },
    { id: "a-owner", name: "Earlier alphabetically", config: { work: [
      { id: "first-owner-task", title: "Next roster row", status: "working", createdAt: 10 },
    ] } },
  ];
  const rows = collectThreads(ordered, []);
  expect(threadSections(rows, options("all", "none", "created")).flatMap(section => section.rows.map(row => row.task.id)))
    .toEqual(["z-task", "a-task", "first-owner-task"]);
  expect(threadSections(rows, options("all", "none", "status")).flatMap(section => section.rows.map(row => row.task.id)))
    .toEqual(["z-task", "a-task", "first-owner-task"]);
});

test("thread filters, grouping and folds change the real Shell list", async () => {
  const app = await open("./ThreadListFixture.tsx", { width: 1200, height: 900, colorScheme: "light" });
  await app.waitFor("text:7 项工作", { timeout: 30_000 });
  expect(app.enabled("id:thread-open-fixture-bot-a-waiting")).toBe(false);
  expect(app.texts()).toContain("尚无可打开的线程");
  await app.press("label:状态：全部"); await app.press("text:进行中的工作");
  await app.waitFor("text:4 项工作", { timeout: 30_000 });
  expect(app.count("id:thread-row-fixture-bot-a-done")).toBe(0);
  await app.press("id:thread-section-bot:fixture-bot-a");
  expect(app.count("id:thread-row-fixture-bot-a-live")).toBe(0);
  await app.press("id:thread-section-bot:fixture-bot-a");
  await app.press("label:按 Bot"); await app.press("text:不分组");
  expect(app.count("id:thread-section-recent")).toBe(1);
  await app.press("label:状态优先"); await app.press("text:按创建时间");
  expect(app.texts()).toContain("新近创建");
}, 60_000);

test("opening an archived task preserves exact owner and thread; searching unstarted work never dispatches", async () => {
  const app = await open("./ThreadListFixture.tsx", { width: 1200, height: 900 });
  await app.waitFor("text:7 项工作", { timeout: 30_000 });
  await app.type("id:roster-search", "历史评审");
  await app.waitFor("text:1 项工作", { timeout: 30_000 });
  await app.press("id:thread-open-fixture-bot-b-old");
  await app.waitFor('text:[{"botId":"fixture-bot-b","taskId":"old","threadId":"thread-old"}]', { timeout: 30_000 });
  await app.clear("id:roster-search"); await app.type("id:roster-search", "等待空闲");
  expect(app.enabled("id:thread-open-fixture-bot-a-waiting")).toBe(false);
  expect(app.texts()).toContain('[{"botId":"fixture-bot-b","taskId":"old","threadId":"thread-old"}]');
}, 60_000);

test("new thread list renders normal and narrow; 200 added rows remain searchable", async () => {
  const app = await open("./ThreadListFixture.tsx", { width: 1200, height: 900, colorScheme: "light" });
  await app.waitFor("text:7 项工作", { timeout: 30_000 });
  await app.screenshot(".nsh/validation-tsx/thread-list-light.png");
  await app.press("label:载入 200 项长列表");
  await app.waitFor("text:207 项工作", { timeout: 30_000 });
  await app.type("id:roster-search", "· 199");
  await app.waitFor("text:1 项工作", { timeout: 30_000 });
  expect(app.count("id:thread-open-fixture-bot-a-long-199")).toBe(1);
  await app.setViewport(800, 560); await app.setColorScheme("dark");
  await app.screenshot(".nsh/validation-tsx/thread-list-dark-narrow.png");
}, 60_000);

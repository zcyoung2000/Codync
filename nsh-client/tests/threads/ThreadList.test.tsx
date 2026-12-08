import { expect, open, test } from "nsh/test";
import { collectThreads, threadMetadata, threadSections, threadStatus, threadsPartial, type ThreadFilter, type ThreadGrouping, type ThreadOrder } from "../../src/features/chat/thread-list";
import { object, type JsonObject } from "../../src/features/contracts";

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

test("folder grouping follows routine then own folder and excludes Bot cwd and live worktrees", () => {
  const rows = collectThreads([{ id: "owner", name: "Owner", config: { cwd: "/bot", work: [
    { id: "routine", title: "Daily", status: "done", createdAt: 8, source: { kind: "routine", id: "daily" }, ownFolder: true, folder: "/outside" },
    { id: "own", title: "Own", status: "done", createdAt: 7, ownFolder: true, folder: "/own" },
    { id: "outside", title: "Outside", status: "done", createdAt: 6, folder: "/outside" },
    { id: "bot", title: "Bot folder", status: "done", createdAt: 5, folder: "/bot" },
    { id: "tree", title: "Worktree", status: "done", createdAt: 4, folder: "/checkout/sub", worktree: { branch: "topic", path: "/checkout" } },
    { id: "request", title: "Request", status: "done", createdAt: 3, source: { kind: "request", id: "request" }, folder: "/outside" },
    { id: "fallback", title: "Nightly", status: "done", createdAt: 2, source: { kind: "routine" } },
  ] } }], []);
  const sections = threadSections(rows, options("all", "folder", "created"));
  expect(sections.map(section => section.key)).toEqual(["routine:owner:daily", "folder:own", "folder:/outside", "routine:owner:Nightly", "recent"]);
  expect(sections.find(section => section.key === "folder:/outside")?.rows.map(row => row.task.id)).toEqual(["outside", "request"]);
  expect(sections.find(section => section.key === "recent")?.rows.map(row => row.task.id)).toEqual(["bot", "tree"]);
});

test("metadata keeps public pairs and defaults without reconstructing missing paths", () => {
  const owner: JsonObject = { id: "owner", config: { cwd: "/managed", managedWorkspace: true } };
  const metadata = threadMetadata({ key: "task", owner, task: { folder: "", worktree: { path: "/partial" }, source: { kind: "request", id: "request" }, startedAt: null, endedAt: 0 } });
  expect(metadata.folder).toBe(null);
  expect(metadata.ownFolder).toBe(false);
  expect(metadata.cwd).toBe(null);
  expect(metadata.worktree).toBe(null);
  expect(metadata.startedAt).toBe(null);
  expect(metadata.endedAt).toBe(0);
  expect(metadata.source).toEqual({ kind: "request", id: "request" });
  expect(threadMetadata({ key: "pair", owner, task: { worktree: { branch: "topic", path: "/tree", cwd: "/private" } } }).worktree).toEqual({ branch: "topic", path: "/tree" });
  const rows = collectThreads([{ ...owner, config: { ...object(owner.config), work: [{ id: "managed", status: "done", folder: "/managed" }] } }], []);
  expect(threadSections(rows, options("all", "folder")).map(section => section.key)).toEqual(["folder:/managed"]);
});

test("status and activity combine and activity never uses updatedAt", () => {
  const rows = collectThreads([{ id: "owner", config: { work: [
    { id: "needs", status: "needsYou", createdAt: 1 },
    { id: "old-working", status: "working", createdAt: 1, startedAt: 90 },
    { id: "new-working", status: "working", createdAt: 10, startedAt: null, updatedAt: 1000 },
    { id: "ended", status: "done", createdAt: 2, endedAt: 100 },
    { id: "zero", status: "done", createdAt: 20, startedAt: 200, endedAt: 0 },
  ] } }], []);
  const ids = (order: ThreadOrder, active: boolean) => threadSections(rows, { ...options("all", "none", order), active }).flatMap(section => section.rows.map(row => row.task.id));
  expect(ids("status", true)).toEqual(["needs", "old-working", "new-working", "ended", "zero"]);
  expect(ids("created", true)).toEqual(["needs", "ended", "old-working", "new-working", "zero"]);
  expect(ids("status", false)).toEqual(["needs", "new-working", "old-working", "zero", "ended"]);
  expect(ids("created", false)).toEqual(["needs", "zero", "new-working", "ended", "old-working"]);
});

test("Bot and computer groups keep roster order even when the first owner has only archived work", () => {
  const owners: JsonObject[] = [
    { id: "first", name: "First", config: { work: [] } },
    { id: "second", name: "Second", config: { work: [{ id: "new", status: "done", createdAt: 100 }] } },
    { id: "plain-one", config: { plain: true, work: [{ id: "plain", status: "done", createdAt: 1 }] } },
    { id: "plain-two", config: { plain: true, work: [{ id: "plain", status: "done", createdAt: 2 }] } },
  ];
  const rows = collectThreads(owners, [{ botId: "first", id: "old", status: "done", createdAt: 1 }]);
  expect(threadSections(rows, options()).map(section => section.key)).toEqual(["bot:first", "bot:second", "bot:plain"]);
  const grouped = threadSections(rows, { ...options("all", "computer"), computerOf: owner => owner.id === "second" ? "Alpha" : "Zeta" });
  expect(grouped.map(section => section.key)).toEqual(["computer:Zeta", "computer:Alpha"]);
  expect(threadSections(rows, options("all", "computer")).map(section => section.key)).toEqual(["recent"]);
});

test("truncated metadata never becomes an exact folder group and partial lists stay marked", () => {
  const owners: JsonObject[] = [{ id: "owner", config: { workTruncated: true, work: [
    { id: "complete", status: "done", folder: "/complete" },
    { id: "partial", status: "done", folder: "/prefix", ownFolder: true, truncated: true },
  ] } }];
  const rows = collectThreads(owners, []);
  expect(threadSections(rows, options("all", "folder")).map(section => section.key)).toEqual(["folder:/complete", "recent"]);
  expect(threadsPartial(owners, [], null)).toBe(true);
  expect(threadsPartial([], [], { bots: true })).toBe(true);
  expect(threadsPartial([], [], { budget: true })).toBe(true);
  expect(threadsPartial([{ id: "partial", truncated: true }], [], null)).toBe(true);
  expect(threadsPartial([], [{ truncated: true }], null)).toBe(true);
  expect(threadsPartial([], [], null)).toBe(false);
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
  await app.press("label:状态优先"); await app.press("text:取消状态优先");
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

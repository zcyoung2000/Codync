import { expect, test } from "nsh/test";
import type { FilePreview } from "../../src/features/chat/contracts";
import { canCopy, decisionChoices, entryFiles, fileCurrent, permissionOptions, PreviewRequest, previewValid, threadItems, timeline } from "../../src/features/chat/model";
import { entryTarget } from "../../src/features/chat/session";
import { decision, deferred, harness, message, permission, targetA, targetB } from "./harness";

const attachment = { id: "attachment-a", name: "长文.txt", size: 12, kind: "attachment" as const };
const shared = { id: "12345678-1234-1234-1234-123456789abc", name: "报告.md", size: 12, sha256: "a".repeat(64) };

test("streaming replaces a stable row and queue splitting never loses messages", () => {
  const first = message();
  const update = { ...first, rev: 2, text: "流式更新", data: { final: false } };
  const queued = { ...message("queued"), seq: 3, kind: "user", data: { status: "queued" } };
  const removed = { ...message("removed"), seq: 4, data: { removed: true } };
  const working = timeline([queued, first, update, removed], true);
  expect(working.messages.map(entry => entry.text)).toEqual(["流式更新"]);
  expect(working.queue.map(entry => entry.id)).toEqual(["queued"]);
  const idle = timeline([queued, update], false);
  expect(idle.messages.map(entry => entry.id)).toEqual([first.id, "queued"]);
  expect(idle.queue).toEqual([]);
});

test("unconfirmed local messages stay after canonical history without becoming remotely actionable", () => {
  const local = { ...message("local-unsent"), seq: -1, local: true, kind: "user", text: "本地待发送" };
  const rows = timeline([local, message()], false).messages;
  expect(rows.map(entry => entry.id)).toEqual(["message-a", "local-unsent"]);
  expect(entryFiles(local)).toEqual([]);
});

test("same-named threads keep stable real task and Bot identity", () => {
  const threads = [
    { botId: "bot-a", taskId: "one", threadId: "thread-1", title: "同名", status: "working" },
    { botId: "bot-a", taskId: "two", threadId: "thread-2", title: "同名", status: "working" },
    { botId: "bot-b", taskId: "one", threadId: "thread-other", title: "同名", status: "working" },
  ];
  expect(threadItems(threads, "bot-a").map(item => item.value)).toEqual(["main", '["bot-a","one","thread-1"]', '["bot-a","two","thread-2"]']);
});

test("approval labels retain actual option IDs and unknown names", () => {
  const entry = permission();
  entry.data.options = [{ optionId: "custom", kind: "future", name: "自定义批准" }, { optionId: "deny", kind: "reject_once" }, { optionId: "allow", kind: "allow_once" }];
  expect(permissionOptions(entry)).toEqual([{ id: "allow", label: "允许一次" }, { id: "deny", label: "拒绝" }, { id: "custom", label: "自定义批准" }]);
  expect(decisionChoices(decision())).toEqual(["继续", "停止"]);
});

test("shared file cards require actual final author and safe unique metadata", () => {
  const entry = message();
  entry.data = { final: true, author: entry.botId, files: [shared], attachments: [attachment] };
  expect(entryFiles(entry).map(file => file.kind)).toEqual(["attachment", "shared"]);
  expect(entryFiles({ ...entry, data: { ...entry.data, author: "another-bot" } }).map(file => file.kind)).toEqual(["attachment"]);
  expect(entryFiles({ ...entry, data: { ...entry.data, files: [shared, shared] } }).map(file => file.kind)).toEqual(["attachment"]);
  expect(entryFiles({ ...entry, data: { ...entry.data, files: [{ ...shared, name: "../unsafe" }] } }).map(file => file.kind)).toEqual(["attachment"]);
});

test("preview identity rejects metadata replacement and owner changes", () => {
  const { port, state } = harness();
  state.messages = [{ ...message(), data: { attachments: [attachment] } }];
  const entry = entryTarget(state.messages[0]);
  expect(fileCurrent(port, targetA, entry, attachment)).toBe(true);
  state.messages = [{ ...state.messages[0], data: { attachments: [{ ...attachment, size: 100 }] } }];
  expect(fileCurrent(port, targetA, entry, attachment)).toBe(false);
  state.target = targetB;
  expect(canCopy(port, targetA, entry)).toBe(false);
});

test("only verified text or inert image bytes can be shown as a preview", () => {
  const entry = entryTarget(message());
  const preview: FilePreview = { target: entry, fileId: attachment.id, verified: true, kind: "text", text: "安全预览" };
  expect(previewValid(preview, entry, attachment)).toBe(true);
  expect(previewValid({ ...preview, kind: "image", src: "https://unverified.invalid/image.png" }, entry, attachment)).toBe(false);
  expect(previewValid({ ...preview, kind: "image", src: "data:image/svg+xml,<svg/>" }, entry, attachment)).toBe(false);
  expect(previewValid({ ...preview, fileId: "another" }, entry, attachment)).toBe(false);
});

test("late preview after a switch is discarded without opening the new target file", async () => {
  const { port, state } = harness();
  state.messages = [{ ...message(), data: { attachments: [attachment] } }];
  const entry = entryTarget(state.messages[0]);
  const pending = deferred<FilePreview>();
  port.readAttachment = () => pending.promise;
  const request = new PreviewRequest();
  const reading = request.read(port, targetA, entry, attachment);
  state.target = targetB;
  pending.resolve({ target: entry, fileId: attachment.id, verified: true, kind: "text", text: "旧内容" });
  expect(await reading).toBeNull();
});

test("closing or replacing a preview cancels the UI generation only", async () => {
  const { port, state } = harness();
  state.messages = [{ ...message(), data: { attachments: [attachment] } }];
  const entry = entryTarget(state.messages[0]);
  const pending = deferred<FilePreview>();
  port.readAttachment = () => pending.promise;
  const request = new PreviewRequest();
  const reading = request.read(port, targetA, entry, attachment);
  request.cancel();
  pending.resolve({ target: entry, fileId: attachment.id, verified: true, kind: "text", text: "旧内容" });
  expect(await reading).toBeNull();
});

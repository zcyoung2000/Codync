import { expect, test } from "nsh/test";
import { createComposerAccessory } from "../../src/features/chat/accessory";
import type { ChatTarget, SendReceipt } from "../../src/features/chat/contracts";
import { deferred, harness, sendReceipt, targetA, targetB, threadOne, threadTwo, upload } from "./harness";

function setup() {
  const base = harness();
  const controls = { active: true, busy: false, errors: [] as unknown[] };
  const contextFor = (target: ChatTarget) => createComposerAccessory(base.port, target, {
    session: () => base.session,
    active: () => controls.active,
    busy: () => controls.busy,
    report: reason => controls.errors.push(reason),
  });
  return { ...base, controls, contextFor, context: contextFor(targetA) };
}

test("accessory reads actual text and draft revision with detached target snapshots", () => {
  const { session, context } = setup();
  session.edit(targetA, { text: "当前草稿", files: [upload] });
  const snapshot = context.getDraft();
  expect(snapshot).toEqual({ target: targetA, text: "当前草稿", revision: session.draft(targetA).version });
  snapshot.target.botId = "changed-snapshot";
  context.target.epoch = 999;
  expect(context.getDraft().target).toEqual(targetA);
  expect(context.capture()?.target).toEqual(targetA);
});

test("accessory set updates text only, consumes the ticket and never sends", () => {
  const { session, context, state } = setup();
  const reply = { id: "quote-a", author: "user", text: "保留引用" };
  session.edit(targetA, { text: "原稿", files: [upload], reply });
  const ticket = context.capture()!;
  expect(context.set(ticket, "假识别结果，仅数据 fixture")).toBe(true);
  expect(session.draft(targetA).text).toBe("假识别结果，仅数据 fixture");
  expect(session.draft(targetA).files).toEqual([upload]);
  expect(session.draft(targetA).reply).toEqual(reply);
  expect(context.getDraft().revision > ticket.version).toBe(true);
  expect(context.set(ticket, "重复迟到结果")).toBe(false);
  expect(context.append(ticket, "重复追加")).toBe(false);
  expect(state.sent.length).toBe(0);
});

test("accessory can clear text without losing files or quote", () => {
  const { session, context } = setup();
  const reply = { id: "quote-a", author: "user", text: "保留引用" };
  session.edit(targetA, { text: "文字", files: [upload], reply });
  expect(context.set(context.capture()!, "")).toBe(true);
  expect(session.draft(targetA)).toEqual({ version: context.getDraft().revision, text: "", files: [upload], reply });
});

test("accessory append uses draft-end newline semantics and rejects empty results", () => {
  const { session, context } = setup();
  expect(context.append(context.capture()!, "")).toBe(false);
  for (const [text, expected] of [["", "转写"], ["原稿", "原稿\n转写"], ["原稿\n", "原稿\n转写"]]) {
    session.edit(targetA, { text });
    expect(context.append(context.capture()!, "转写")).toBe(true);
    expect(context.getDraft().text).toBe(expected);
  }
});

test("same-text manual writes invalidate replacement and append tickets", () => {
  const { session, port, context } = setup();
  session.edit(targetA, { text: "同文" });
  const ticket = context.capture()!;
  session.editCurrent(port, targetA, { text: "同文" });
  expect(context.set(ticket, "旧识别覆盖")).toBe(false);
  expect(context.append(ticket, "旧识别追加")).toBe(false);
  expect(context.getDraft().text).toBe("同文");
});

test("quote cancellation and reselection invalidate an unchanged-text ticket", () => {
  const { session, port, context } = setup();
  const reply = { id: "quote-a", author: "user", text: "引用" };
  session.edit(targetA, { text: "相同正文", reply });
  const ticket = context.capture()!;
  session.editCurrent(port, targetA, { reply: null });
  session.editCurrent(port, targetA, { reply });
  expect(context.append(ticket, "旧识别结果")).toBe(false);
  expect(session.draft(targetA).reply).toEqual(reply);
  expect(context.getDraft().text).toBe("相同正文");
});

test("file-only edits invalidate a captured text insertion", () => {
  const { session, port, context } = setup();
  session.edit(targetA, { text: "附件独立变化" });
  const ticket = context.capture()!;
  session.editCurrent(port, targetA, { files: [upload] });
  expect(context.set(ticket, "不能覆盖")).toBe(false);
  expect(session.draft(targetA).files).toEqual([upload]);
});

test("Bot A to B to A cannot restore a ticket from the old target epoch", () => {
  const { session, state, context, contextFor } = setup();
  session.edit(targetA, { text: "A 草稿" });
  session.edit(targetB, { text: "B 草稿" });
  const ticket = context.capture()!;
  state.target = targetB;
  expect(context.set(ticket, "不能写入 B")).toBe(false);
  expect(context.disabled()).toBe(true);
  state.target = { ...targetA, epoch: 30 };
  const current = contextFor(state.target);
  expect(current.append(ticket, "不能 ABA 绕过")).toBe(false);
  expect(context.capture()).toBe(null);
  expect(current.getDraft().text).toBe("A 草稿");
  expect(session.draft(targetB).text).toBe("B 草稿");
});

test("accessory cannot accept another context target's ticket even when that target is current", () => {
  const { session, state, context, contextFor } = setup();
  state.target = targetB;
  const other = contextFor(targetB);
  expect(context.set(other.capture()!, "错误 context")).toBe(false);
  expect(session.draft(targetB).text).toBe("");
});

test("two threads of the same Bot retain distinct target and draft identities", () => {
  const { session, state, contextFor } = setup();
  state.target = threadOne;
  session.edit(threadOne, { text: "线程一", files: [upload] });
  const first = contextFor(threadOne);
  const ticket = first.capture()!;
  state.target = threadTwo;
  session.edit(threadTwo, { text: "线程二" });
  const second = contextFor(threadTwo);
  expect(second.append(ticket, "不能迁移")).toBe(false);
  expect(second.set(second.capture()!, "线程二新稿")).toBe(true);
  expect(session.draft(threadOne).text).toBe("线程一");
  expect(session.draft(threadOne).files).toEqual([upload]);
});

test("pending send blocks capture and a previously captured late insertion", async () => {
  const { session, port, context } = setup();
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  session.edit(targetA, { text: "提交草稿" });
  const ticket = context.capture()!;
  const sending = session.send(port, targetA, true);
  expect(context.busy()).toBe(true);
  expect(context.disabled()).toBe(true);
  expect(context.capture()).toBe(null);
  expect(context.append(ticket, "不能写入提交版本")).toBe(false);
  pending.resolve(sendReceipt(targetA));
  await sending;
  expect(context.set(ticket, "成功后旧结果")).toBe(false);
  expect(context.getDraft().text).toBe("");
});

test("Unknown survives edits and target epochs and blocks direct and accessory insertion", async () => {
  const { session, port, context, contextFor, state } = setup();
  session.edit(targetA, { text: "未确认提交" });
  const ticket = context.capture()!;
  port.send = async target => sendReceipt(target, "unknown");
  await session.send(port, targetA, true);
  expect(context.unknown()).toBe(true);
  expect(context.busy()).toBe(false);
  expect(context.disabled()).toBe(true);
  expect(context.capture()).toBe(null);
  expect(context.set(ticket, "不能覆盖 Unknown")).toBe(false);
  expect(session.captureInsertion(port, targetA)).toBe(null);
  expect(session.appendInsertion(port, ticket, "不能绕过 context")).toBe(false);
  session.edit(targetA, { text: "用户编辑后的草稿" });
  state.target = targetB;
  state.target = { ...targetA, epoch: 40 };
  const current = contextFor(state.target);
  expect(current.unknown()).toBe(true);
  expect(current.capture()).toBe(null);
  expect(current.getDraft().text).toBe("用户编辑后的草稿");
});

test("Unknown review exposes busy and Unknown without permitting capture", async () => {
  const { session, port, context } = setup();
  session.edit(targetA, { text: "核对原请求" });
  port.send = async target => sendReceipt(target, "unknown");
  await session.send(port, targetA, true);
  const pending = deferred<SendReceipt>();
  port.reviewSend = () => pending.promise;
  const reviewing = session.reviewSend(port, targetA);
  expect(context.busy()).toBe(true);
  expect(context.unknown()).toBe(true);
  expect(context.capture()).toBe(null);
  pending.resolve(sendReceipt(targetA, "rejected"));
  await reviewing;
  expect(context.busy()).toBe(false);
  expect(context.unknown()).toBe(false);
  expect(context.disabled()).toBe(false);
});

test("read-only capability is checked again when the recognition result arrives", () => {
  const { session, port, context, state } = setup();
  const ticket = context.capture()!;
  state.activity.talk = false;
  expect(context.readOnly()).toBe(true);
  expect(context.disabled()).toBe(true);
  expect(context.capture()).toBe(null);
  expect(context.append(ticket, "旧识别")).toBe(false);
  expect(session.setInsertion(port, ticket, "不能绕过 context")).toBe(false);
  expect(context.getDraft().text).toBe("");
});

test("local picker and granted-file reading busy gates capture and completion", () => {
  const { context, controls } = setup();
  const ticket = context.capture()!;
  controls.busy = true;
  expect(context.busy()).toBe(true);
  expect(context.disabled()).toBe(true);
  expect(context.capture()).toBe(null);
  expect(context.set(ticket, "本地附件正在读取")).toBe(false);
});

test("actual upload staging blocks direct and accessory insertion without consuming the draft", async () => {
  const { session, port, context } = setup();
  const pending = deferred<typeof upload>();
  port.stageUpload = () => pending.promise;
  session.edit(targetA, { text: "附件暂存前草稿" });
  const ticket = context.capture()!;
  const attaching = session.attach(port, targetA, [new File(["abc"], upload.name)], true);
  expect(context.busy()).toBe(true);
  expect(context.capture()).toBe(null);
  expect(context.append(ticket, "不能挤进附件版本")).toBe(false);
  expect(session.setInsertion(port, ticket, "不能绕过 context")).toBe(false);
  pending.resolve(upload);
  await attaching;
  expect(context.busy()).toBe(false);
  expect(context.append(ticket, "附件完成后仍旧过期")).toBe(false);
  expect(session.draft(targetA).text).toBe("附件暂存前草稿");
  expect(session.draft(targetA).files).toEqual([upload]);
});

test("disposed composer rejects callbacks even if target and draft are unchanged", () => {
  const { context, controls } = setup();
  const ticket = context.capture()!;
  controls.active = false;
  expect(context.disabled()).toBe(true);
  expect(context.capture()).toBe(null);
  expect(context.append(ticket, "页面卸载后的结果")).toBe(false);
  expect(context.set(ticket, "页面卸载后的替换")).toBe(false);
});

test("working, offline drafting and unknown legacy talk flags do not become submission busy", () => {
  const { session, context, state } = setup();
  state.online = false;
  state.activity.working = true;
  state.activity.talkFiles = false;
  session.edit(targetA, { text: "离线草稿", files: [upload] });
  expect(context.busy()).toBe(false);
  expect(context.readOnly()).toBe(false);
  expect(context.disabled()).toBe(false);
  expect(context.append(context.capture()!, "仅保存文字")).toBe(true);
  expect(state.sent.length).toBe(0);
  expect(session.draft(targetA).files).toEqual([upload]);
});

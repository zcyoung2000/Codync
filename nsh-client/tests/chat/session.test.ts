import { expect, test } from "nsh/test";
import type { ActionReceipt, ChatEntry, ChatTarget, ReactionResult, SendReceipt } from "../../src/features/chat/contracts";
import { actionAllowed, entryKey, entryTarget, ownAnswerAllowed } from "../../src/features/chat/session";
import { actionReceipt, decision, deferred, harness, message, permission, reactionResult, sendReceipt, targetA, targetB, threadOne, threadTwo, upload } from "./harness";

test("same text rewritten after submit is a new draft generation", async () => {
  const { session, port } = harness();
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  session.edit(targetA, { text: "相同正文" });
  const sending = session.send(port, targetA, true);
  session.edit(targetA, { text: "相同正文" });
  pending.resolve(sendReceipt(targetA));
  await sending;
  expect(session.draft(targetA).text).toBe("相同正文");
});

test("cancel and reselect the same quote protects the next draft", async () => {
  const { session, port, state } = harness();
  const entry = entryTarget(state.messages[0]);
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  session.edit(targetA, { text: "回答" });
  session.quote(port, targetA, entry);
  const sending = session.send(port, targetA, true);
  session.editCurrent(port, targetA, { reply: null });
  session.quote(port, targetA, entry);
  pending.resolve(sendReceipt(targetA));
  await sending;
  expect(session.draft(targetA).reply?.id).toBe(entry.id);
  expect(session.draft(targetA).text).toBe("回答");
});

test("a late send cannot clear a changed quote in the saved original lane", async () => {
  const { session, port, state } = harness();
  state.messages.push(message("message-b"));
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  session.edit(targetA, { text: "相同正文" });
  session.quote(port, targetA, entryTarget(state.messages[0]));
  const sending = session.send(port, targetA, true);
  session.quote(port, targetA, entryTarget(state.messages[1]));
  state.target = targetB;
  session.edit(targetB, { text: "另一个 Bot 的新稿", files: [upload] });
  pending.resolve(sendReceipt(targetA));
  await sending;
  state.target = { ...targetA, epoch: 9 };
  expect(session.draft(state.target).reply?.id).toBe("message-b");
  expect(session.draft(targetB).text).toBe("另一个 Bot 的新稿");
  expect(session.draft(targetB).files).toEqual([upload]);
});

test("only an unchanged submitted draft clears after confirmed send", async () => {
  const { session, port } = harness();
  session.edit(targetA, { text: "已提交", files: [upload] });
  await session.send(port, targetA, true);
  expect(session.draft(targetA).text).toBe("");
  expect(session.draft(targetA).files).toEqual([]);
});

test("same Bot different tasks isolate text files and a legacy saved quote", async () => {
  const { session, port, state } = harness();
  state.target = threadOne;
  state.messages = [message("thread-message", "thread-1")];
  session.edit(threadOne, { text: "任务一", files: [upload] });
  session.edit(threadOne, { reply: { id: state.messages[0].id, author: "thread-1", text: state.messages[0].text } });
  state.target = threadTwo;
  session.edit(threadTwo, { text: "任务二" });
  expect(session.draft(threadTwo).files).toEqual([]);
  expect(session.draft(threadTwo).reply).toBeNull();
  expect(session.draft(threadOne).text).toBe("任务一");
  expect(session.draft(threadOne).files).toEqual([upload]);
  expect(session.draft(threadOne).reply?.id).toBe("thread-message");
});

for (const outcome of ["notSent", "rejected"] as const) {
  test(`${outcome} preserves the originating draft and allows explicit retry`, async () => {
    const { session, port } = harness();
    session.edit(targetA, { text: "保留我", files: [upload] });
    port.send = async target => sendReceipt(target, outcome);
    await session.send(port, targetA, true);
    expect(session.draft(targetA).text).toBe("保留我");
    expect(session.draft(targetA).files).toEqual([upload]);
    expect(session.canSend(port, targetA, true)).toBe(true);
  });
}

test("Unknown send remains locked through edits and Bot switches", async () => {
  const { session, port, state } = harness();
  port.send = async target => sendReceipt(target, "unknown");
  session.edit(targetA, { text: "原请求" });
  await session.send(port, targetA, true);
  state.target = targetB;
  session.edit(targetA, { text: "改了正文", reply: { id: "quote-new", text: "新引用", author: "user" } });
  state.target = { ...targetA, epoch: 8 };
  expect(await session.send(port, state.target, true)).toBe(false);
  expect(session.sendState(targetA).unknown).toBe(true);
  expect(state.reads.length).toBe(0);
});

test("explicit review binds the original request epoch and preserves a newer draft", async () => {
  const { session, port, state } = harness();
  port.send = async target => sendReceipt(target, "unknown", "exact-request");
  session.edit(targetA, { text: "原请求" });
  await session.send(port, targetA, true);
  state.target = { ...targetA, epoch: 8 };
  session.edit(state.target, { text: "新稿" });
  await session.reviewSend(port, state.target);
  expect(state.reads).toEqual([{ target: targetA, id: "exact-request" }]);
  expect(session.sendState(targetA).unknown).toBe(false);
  expect(session.draft(targetA).text).toBe("新稿");
});

test("wrong-target success remains Unknown", async () => {
  const { session, port } = harness();
  session.edit(targetA, { text: "原请求" });
  port.send = async () => sendReceipt(targetB);
  await session.send(port, targetA, true);
  expect(session.draft(targetA).text).toBe("原请求");
  expect(session.sendState(targetA).unknown).toBe(true);
});

test("review cannot replace the original request or nonce with another success", async () => {
  const { session, port } = harness();
  session.edit(targetA, { text: "原请求" });
  port.send = async target => sendReceipt(target, "unknown", "original-request");
  await session.send(port, targetA, true);
  port.reviewSend = async target => ({ ...sendReceipt(target, "sent", "original-request"), nonce: "other-nonce" });
  await session.reviewSend(port, targetA);
  expect(session.sendState(targetA).unknown).toBe(true);
  expect(session.draft(targetA).text).toBe("原请求");
  port.reviewSend = async target => sendReceipt(target, "sent", "other-request");
  await session.reviewSend(port, targetA);
  expect(session.sendState(targetA).unknown).toBe(true);
});

test("late send admission review matches the original command before accepting a runtime receipt", async () => {
  const { session, port } = harness();
  const commandId = "9";
  session.edit(targetA, { text: "原消息" });
  port.send = async target => ({ id: `command:${commandId}`, commandId, target: { ...target }, outcome: "unknown", message: "命令回执暂未到达" });
  await session.send(port, targetA, true);
  expect(session.sendState(targetA).unknown).toBe(true);
  port.reviewSend = async target => ({ id: "runtime-send-9", commandId: "different-command", target: { ...target }, outcome: "sent", message: "错误关联" });
  await session.reviewSend(port, targetA);
  expect(session.sendState(targetA).unknown).toBe(true);
  expect(session.draft(targetA).text).toBe("原消息");
  port.reviewSend = async target => ({ id: "runtime-send-9", commandId, target: { ...target }, outcome: "unknown", message: "原命令已确认，传输仍未确认" });
  await session.reviewSend(port, targetA);
  port.reviewSend = async target => ({ id: "another-runtime-send", commandId, target: { ...target }, outcome: "sent", message: "错误传输编号" });
  await session.reviewSend(port, targetA);
  expect(session.sendState(targetA).unknown).toBe(true);
  expect(session.draft(targetA).text).toBe("原消息");
  port.reviewSend = async target => ({ id: "runtime-send-9", commandId, target: { ...target }, outcome: "sent", message: "原发送已确认" });
  await session.reviewSend(port, targetA);
  expect(session.sendState(targetA).unknown).toBe(false);
  expect(session.draft(targetA).text).toBe("");
});

test("a failed old submit cannot clear a newer reply or attachments", async () => {
  const { session, port } = harness();
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  session.edit(targetA, { text: "同一正文" });
  const sending = session.send(port, targetA, true);
  session.edit(targetA, { reply: { id: "new-quote", author: "user", text: "新引用" }, files: [upload] });
  pending.resolve(sendReceipt(targetA, "rejected"));
  await sending;
  expect(session.draft(targetA).reply?.id).toBe("new-quote");
  expect(session.draft(targetA).files).toEqual([upload]);
});

test("readonly and file capability guards prevent callbacks from dispatching", async () => {
  const { session, port, state } = harness();
  session.edit(targetA, { text: "文字", files: [upload] });
  state.activity.talk = false;
  expect(await session.send(port, targetA, true)).toBe(false);
  state.activity.talk = true;
  state.activity.talkFiles = false;
  expect(await session.send(port, targetA, true)).toBe(false);
  expect(await session.attach(port, targetA, [new File(["abc"], "new.txt")])).toBe(false);
  expect(state.sent.length).toBe(0);
  expect(state.staged).toBe(0);
  expect(session.draft(targetA).files).toEqual([upload]);
  session.edit(targetA, { files: [] });
  expect(await session.send(port, targetA, true)).toBe(true);
});

test("unknown legacy talk capabilities retain compatible text sending", async () => {
  const { session, port } = harness();
  session.edit(targetA, { text: "兼容旧 Host" });
  expect(await session.send(port, targetA, true)).toBe(true);
});

test("pending staging blocks submission and a late file cannot enter a changed draft", async () => {
  const { session, port, state } = harness();
  const pending = deferred<typeof upload>();
  port.stageUpload = () => pending.promise;
  session.edit(targetA, { text: "旧正文" });
  const staging = session.attach(port, targetA, [new File(["abc"], upload.name)]);
  expect(await session.send(port, targetA, true)).toBe(false);
  session.editCurrent(port, targetA, { text: "新正文" });
  pending.resolve(upload);
  expect(await staging).toBe(false);
  expect(session.draft(targetA).files).toEqual([]);
  expect(session.draft(targetA).text).toBe("新正文");
  expect(state.sent.length).toBe(0);
});

test("switching targets during staging never migrates attachments", async () => {
  const { session, port, state } = harness();
  const pending = deferred<typeof upload>();
  port.stageUpload = () => pending.promise;
  const staging = session.attach(port, targetA, [new File(["abc"], upload.name)]);
  state.target = targetB;
  pending.resolve(upload);
  await staging;
  expect(session.draft(targetA).files).toEqual([]);
  expect(session.draft(targetB).files).toEqual([]);
});

test("quote author and file-only preview follow the official quote shape", () => {
  const { session, port, state } = harness();
  state.messages = [{ ...message(), kind: "user", text: "", data: { attachments: [{ id: "f", name: "设计.pdf", size: 10 }] } }];
  expect(session.quote(port, targetA, entryTarget(state.messages[0]))).toBe(true);
  expect(session.draft(targetA).reply).toEqual({ id: "message-a", author: "user", text: "设计.pdf" });
});

const ineligible: Partial<ChatEntry>[] = [
  { kind: "permission" }, { kind: "notice" }, { kind: "tool" }, { local: true }, { id: "local-temp" }, { seq: -1 }, { id: "" }, { data: { final: false } }, { data: { final: true, removed: true } },
];
test("menu and chip production guard reject nonmessages temporary removed and offline targets", async () => {
  for (const patch of ineligible) {
    const { session, port, state } = harness();
    state.messages = [{ ...message(), ...patch }];
    const entry = entryTarget(state.messages[0]);
    expect(session.canReact(port, targetA, entry, true)).toBe(false);
    expect(await session.react(port, targetA, entry, "👍", true)).toBe(false);
    expect(state.reacted.length).toBe(0);
  }
  const { session, port, state } = harness();
  state.online = false;
  expect(await session.react(port, targetA, entryTarget(state.messages[0]), "👍", true)).toBe(false);
  state.online = true;
  expect(await session.react(port, targetA, entryTarget(state.messages[0]), "👍", false)).toBe(false);
  expect(state.reacted.length).toBe(0);
});

test("reaction toggles serialize the entire entry across different emoji", async () => {
  const { session, port, state } = harness();
  const pending = deferred<ReactionResult>();
  let calls = 0;
  port.react = () => { calls += 1; return pending.promise; };
  const entry = entryTarget(state.messages[0]);
  const first = session.react(port, targetA, entry, "👍", true);
  expect(await session.react(port, targetA, entry, "❤️", true)).toBe(false);
  expect(calls).toBe(1);
  pending.resolve(reactionResult(state.messages[0]));
  await first;
  expect(session.reactionsFor(state.messages[0])).toEqual(["👍"]);
});

for (const evidence of ["missing", "event"] as const) {
  test(`mutation success with ${evidence} evidence cannot confirm a reaction`, async () => {
    const { session, port, state } = harness();
    port.react = async () => {
      const result = reactionResult(state.messages[0]);
      if (evidence === "missing") delete result.observation;
      else result.observation!.source = "event";
      return result;
    };
    const entry = entryTarget(state.messages[0]);
    await session.react(port, targetA, entry, "👍", true);
    expect(session.reactionState(entry)?.unknown).toBe(true);
    state.messages = [{ ...state.messages[0], rev: 3, data: { final: true, reactions: ["👍"] } }];
    expect(await session.react(port, targetA, entry, "👍", true)).toBe(false);
  });
}

test("fresh equal-value reactions need explicit continuation and never imply original success", async () => {
  const { session, port, state } = harness();
  port.react = async () => ({ ...reactionResult(state.messages[0]), outcome: "unknown", observation: undefined });
  const entry = entryTarget(state.messages[0]);
  await session.react(port, targetA, entry, "👍", true);
  await session.reviewReaction(port, targetA, entry, true);
  expect(session.reactionState(entry)?.unknown).toBe(true);
  const request = session.reactionState(entry)!.review!.request;
  expect(session.continueReaction(port, targetA, entry, request, true)).toBe(true);
  expect(session.reactionState(entry)?.notice).toContain("原切换仍未确认");
  expect(state.reacted.length).toBe(0);
});

test("switching away and back cannot reuse an old reaction reconciliation", async () => {
  const { session, port, state } = harness();
  const entry = entryTarget(state.messages[0]);
  port.react = async () => ({ ...reactionResult(state.messages[0]), outcome: "unknown" });
  await session.react(port, targetA, entry, "👍", true);
  await session.reviewReaction(port, targetA, entry, true);
  const request = session.reactionState(entry)!.review!.request;
  state.target = { ...targetA, epoch: 10 };
  expect(session.continueReaction(port, state.target, entry, request, true)).toBe(false);
  expect(session.reactionState(entry)?.unknown).toBe(true);
});

test("a late reaction never replaces a newer projection or another Bot entry", async () => {
  const { session, port, state } = harness();
  const pending = deferred<ReactionResult>();
  const original = state.messages[0];
  port.react = () => pending.promise;
  const reacting = session.react(port, targetA, entryTarget(original), "👍", true);
  state.target = targetB;
  state.messages = [message(original.id, "bot-b")];
  pending.resolve(reactionResult(original));
  await reacting;
  expect(session.reactionsFor(state.messages[0])).toEqual([]);
  state.target = targetA;
  state.messages = [{ ...original, rev: 20, data: { final: true, reactions: ["👀"] } }];
  expect(session.reactionsFor(state.messages[0])).toEqual(["👀"]);
});

test("deleted or sequence-replaced entries reject old callbacks", async () => {
  const { session, port, state } = harness();
  const original = entryTarget(state.messages[0]);
  state.messages = [{ ...state.messages[0], seq: 55 }];
  expect(await session.react(port, targetA, original, "👍", true)).toBe(false);
  expect(session.quote(port, targetA, original)).toBe(false);
  expect(state.reacted.length).toBe(0);
});

test("reaction Rejected is retryable without optimistic state changes", async () => {
  const { session, port, state } = harness();
  port.react = async () => ({ ...reactionResult(state.messages[0]), outcome: "failed" });
  const entry = entryTarget(state.messages[0]);
  await session.react(port, targetA, entry, "👍", true);
  expect(session.reactionsFor(state.messages[0])).toEqual([]);
  expect(session.canReact(port, targetA, entry, true)).toBe(true);
});

test("permission callbacks dispatch only the current real option to its owner", async () => {
  const { session, port, state } = harness();
  const card = permission();
  state.messages = [card];
  const entry = entryTarget(card);
  expect(await session.entryAction(port, targetA, { kind: "permission", entry, optionId: "fabricated" }, true)).toBe(false);
  expect(await session.entryAction(port, targetB, { kind: "permission", entry, optionId: "allow-id" }, true)).toBe(false);
  expect(state.actions.length).toBe(0);
  await session.entryAction(port, targetA, { kind: "permission", entry, optionId: "allow-id" }, true);
  expect(state.actions).toEqual([{ target: targetA, action: { kind: "permission", entry, optionId: "allow-id" } }]);
  expect(session.entryBusy(targetA, entry)).toBe(true);
  state.messages = [{ ...card, data: { ...card.data, status: "answered" } }];
  session.reconcile(state.messages);
  expect(actionAllowed(port, targetA, { kind: "permission", entry, optionId: "allow-id" }, true)).toBe(false);
});

test("pending and Unknown approval locks cover all options and survive target changes", async () => {
  const { session, port, state } = harness();
  const card = permission();
  state.messages = [card];
  const entry = entryTarget(card);
  const pending = deferred<ActionReceipt>();
  port.action = () => pending.promise;
  const action = session.entryAction(port, targetA, { kind: "permission", entry, optionId: "allow-id" }, true);
  expect(await session.entryAction(port, targetA, { kind: "permission", entry, optionId: "deny-id" }, true)).toBe(false);
  pending.resolve(actionReceipt(targetA, entry, "unknown"));
  await action;
  state.target = { ...targetA, epoch: 10 };
  expect(await session.entryAction(port, state.target, { kind: "permission", entry, optionId: "deny-id" }, true)).toBe(false);
});

test("wrong-owner action receipts remain unconfirmed", async () => {
  const { session, port, state } = harness();
  const card = permission();
  state.messages = [card];
  const entry = entryTarget(card);
  port.action = async () => actionReceipt(targetB, entry);
  await session.entryAction(port, targetA, { kind: "permission", entry, optionId: "allow-id" }, true);
  expect(session.actionState(entryKey(entry))?.unknown).toBe(true);
});

test("queue controls require declared capability and the current queued entry", async () => {
  const { session, port, state } = harness();
  const card: ChatEntry = { ...message(), kind: "user", data: { status: "queued" } };
  state.messages = [card];
  const entry = entryTarget(card);
  state.activity.canQueueActions = false;
  expect(await session.entryAction(port, targetA, { kind: "steer", entry }, true)).toBe(false);
  state.activity.canQueueActions = true;
  state.messages = [{ ...card, data: { status: "sent" } }];
  expect(await session.entryAction(port, targetA, { kind: "unqueue", entry }, true)).toBe(false);
  expect(state.actions.length).toBe(0);
});

test("inline own words use the existing send path without consuming the main draft", async () => {
  const { session, port, state } = harness();
  const card = decision();
  state.messages = [card];
  const entry = entryTarget(card);
  session.edit(targetA, { text: "聊天未发送内容", files: [upload], reply: { id: "quote-1", author: "user", text: "引用" } });
  session.editAnswer(port, targetA, entry, "我自己的回答");
  await session.sendAnswer(port, targetA, entry, true);
  expect(state.sent[0]).toEqual({ target: targetA, text: "我自己的回答", files: [], reply: null });
  expect(session.draft(targetA).text).toBe("聊天未发送内容");
  expect(session.draft(targetA).reply?.id).toBe("quote-1");
  expect(session.draft(targetA).files).toEqual([upload]);
});

test("thread and forwarded decisions never offer a free-text answer", () => {
  const { port, state } = harness();
  state.messages = [{ ...decision(), data: { ...decision().data, thread: { taskId: "task-1" } } }];
  expect(ownAnswerAllowed(port, targetA, entryTarget(state.messages[0]))).toBe(false);
  state.target = threadOne;
  state.messages = [decision("thread-1")];
  expect(ownAnswerAllowed(port, threadOne, entryTarget(state.messages[0]))).toBe(false);
});

test("Unknown own answer blocks choices and composer resends for the same lane", async () => {
  const { session, port, state } = harness();
  state.messages = [decision()];
  const entry = entryTarget(state.messages[0]);
  port.send = async target => sendReceipt(target, "unknown");
  session.editAnswer(port, targetA, entry, "自己的回答");
  await session.sendAnswer(port, targetA, entry, true);
  session.edit(targetA, { text: "不能绕过" });
  expect(await session.send(port, targetA, true)).toBe(false);
  expect(await session.entryAction(port, targetA, { kind: "decision", entry, choice: "继续" }, true)).toBe(false);
});

test("readonly targets retain an allowed stop callback", async () => {
  const { session, port, state } = harness();
  let stopped: ChatTarget | null = null;
  state.activity.talk = false;
  state.activity.canStop = true;
  port.stop = async target => { stopped = target; return actionReceipt(target); };
  expect(await session.stop(port, targetA, true)).toBe(true);
  expect(stopped).toEqual(targetA);
});

test("dictation accessory ticket cannot append into edited or switched drafts", () => {
  const { session, port, state } = harness();
  session.edit(targetA, { text: "原稿" });
  const ticket = session.captureInsertion(port, targetA)!;
  session.editCurrent(port, targetA, { reply: { id: "new-quote", author: "user", text: "新引用" } });
  expect(session.appendInsertion(port, ticket, "迟到听写")).toBe(false);
  const next = session.captureInsertion(port, targetA)!;
  state.target = targetB;
  expect(session.appendInsertion(port, next, "不能迁移")).toBe(false);
  state.target = { ...targetA, epoch: 20 };
  expect(session.appendInsertion(port, next, "不能 ABA 绕过")).toBe(false);
  const current = session.captureInsertion(port, state.target)!;
  expect(session.appendInsertion(port, current, "当前听写")).toBe(true);
  expect(session.draft(targetA).text).toBe("原稿\n当前听写");
});

test("thread reaction callbacks retain owner Bot plus task and real entry owner", async () => {
  const { session, port, state } = harness();
  state.target = threadOne;
  state.messages = [message("thread-entry", "thread-1")];
  const entry = entryTarget(state.messages[0]);
  await session.react(port, threadOne, entry, "👍", true);
  expect(state.reacted[0]).toEqual({ target: threadOne, entry: { botId: "thread-1", id: "thread-entry", seq: 2 }, emoji: "👍" });
});

test("save Unknown stays bound despite descriptor property order or page changes", async () => {
  const { session, port, state } = harness();
  const entry = entryTarget(state.messages[0]);
  const file = { id: "file-a", name: "file.txt", kind: "attachment" as const, size: 1 };
  let writes = 0;
  port.saveAttachment = async owner => { writes += 1; return actionReceipt(owner, entry, "unknown"); };
  await session.saveFile(port, targetA, entry, file, () => true);
  state.target = { ...targetA, epoch: 9 };
  const reordered = { size: 1, kind: "attachment" as const, name: "file.txt", id: "file-a" };
  expect(await session.saveFile(port, state.target, entry, reordered, () => true)).toBe(false);
  expect(writes).toBe(1);
});

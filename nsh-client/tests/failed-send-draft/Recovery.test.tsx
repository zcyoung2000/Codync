import { expect, open, test } from "nsh/test";
import type { SendReceipt } from "../../src/features/chat/contracts";
import { deferred, harness, sendReceipt, targetA, targetB, upload } from "../chat/harness";
import { createReceiptFixture, flush } from "./ReceiptFixture";

for (const outcome of ["notSent", "rejected"] as const) {
  test(`${outcome} retains a changed original draft separately and fences the next submission`, async () => {
    const { session, port, state } = harness();
    const pending = deferred<SendReceipt>();
    let submissions = 0;
    port.send = () => { submissions++; return pending.promise; };
    session.edit(targetA, { text: "Original request", files: [upload], reply: { id: "source", author: "user", text: "Original quote" } });
    const original = session.draft(targetA);
    const sending = session.send(port, targetA, true);
    session.edit(targetA, { text: "Next unsent message", files: [], reply: null });
    const current = session.draft(targetA);
    pending.resolve(sendReceipt(targetA, outcome)); await sending;
    expect(session.failedDraft(targetA)).toEqual(original);
    expect(session.draft(targetA)).toEqual(current);
    expect(session.sendState(targetA).failed).toBe(true);
    expect(session.canSend(port, targetA, true)).toBe(false);
    expect(await session.send(port, targetA, true)).toBe(false);
    expect(submissions).toBe(1);
    const copy = session.failedDraft(targetA)!; copy.files[0].name = "changed";
    expect(session.failedDraft(targetA)?.files[0].name).toBe(upload.name);
    state.target = targetB;
    expect(session.failedDraft(targetB)).toBe(null);
    expect(session.restoreFailedDraft(port, targetA)).toBe(false);
    expect(session.discardFailedDraft(port, targetA)).toBe(false);
  });
}

test("local restore waits for an empty current draft, keeps the original quote and drops consumed upload stages", async () => {
  const { session, port, state } = harness();
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  const reply = { id: "source", author: "user", text: "Original quote" };
  session.edit(targetA, { text: "Original text", files: [upload], reply });
  const sending = session.send(port, targetA, true);
  session.edit(targetA, { text: "Next text", files: [], reply: null });
  pending.resolve(sendReceipt(targetA, "rejected")); await sending;
  expect(session.restoreFailedDraft(port, targetA)).toBe(false);
  state.target = { ...targetA, epoch: 8 }; state.online = false;
  session.edit(state.target, { text: "", files: [upload] });
  expect(session.restoreFailedDraft(port, state.target)).toBe(false);
  session.edit(state.target, { files: [], reply });
  expect(session.restoreFailedDraft(port, state.target)).toBe(false);
  session.edit(state.target, { reply: null });
  expect(session.restoreFailedDraft(port, state.target)).toBe(true);
  expect(session.draft(state.target).text).toBe("Original text");
  expect(session.draft(state.target).reply).toEqual(reply);
  expect(session.draft(state.target).files).toEqual([]);
  expect(session.failedDraft(state.target)).toBe(null);
  expect(session.notice(state.target)).toContain("请重新添加附件");
  expect(session.sendState(state.target).pending).toBe(false);
  expect(state.sent).toEqual([]);
});

test("explicit discard keeps current input and permits a new intent, while Unknown has no discard or restore", async () => {
  const { session, port } = harness();
  const pending = deferred<SendReceipt>();
  port.send = () => pending.promise;
  session.edit(targetA, { text: "Original" });
  const sending = session.send(port, targetA, true);
  session.edit(targetA, { text: "Current" });
  pending.resolve(sendReceipt(targetA, "notSent")); await sending;
  expect(session.discardFailedDraft(port, targetA)).toBe(true);
  expect(session.draft(targetA).text).toBe("Current");
  expect(session.canSend(port, targetA, true)).toBe(true);
  port.send = async target => sendReceipt(target, "unknown", "unknown-request");
  await session.send(port, targetA, true);
  expect(session.failedDraft(targetA)).toBe(null);
  expect(session.discardFailedDraft(port, targetA)).toBe(false);
  expect(session.restoreFailedDraft(port, targetA)).toBe(false);
  expect(session.sendState(targetA).unknown).toBe(true);
});

test("the adapter retains the original terminal receipt until failed-draft recovery is recorded", async () => {
  const { store, conversation, calls, publishFailure, retained } = createReceiptFixture();
  try {
    const session = store.chatSession;
    const target = conversation.target()!;
    session.edit(target, { text: "Original text" });
    const sending = session.send(conversation, target, true);
    await flush();
    session.edit(target, { text: "Next input" });
    publishFailure(); await sending;
    conversation.acknowledgeSavedDrafts!("chat"); await flush();
    expect(calls.filter(call => call.name === "ackSend")).toEqual([]);
    expect(retained().outcome).toBe("Rejected");
    const competing = await conversation.send(target, "Library input", [], null);
    expect(competing.outcome).toBe("notSent");
    expect(calls.filter(call => call.name === "send").length).toBe(1);
    session.edit(target, { text: "" });
    expect(session.restoreFailedDraft(conversation, target)).toBe(true);
    expect(calls.filter(call => call.name === "ackSend")).toEqual([]);
    conversation.acknowledgeSavedDrafts!("chat"); await flush();
    expect(calls.filter(call => call.name === "ackSend").map(call => call.body)).toEqual([{ id: "100" }]);
    expect(session.draft(target).text).toBe("Original text");
    expect(calls.filter(call => call.name === "send").length).toBe(1);
  } finally { store.close(); }
});

test("the actual composer exposes failed original input without overwriting newer input or resending", async () => {
  const app = await open("./RecoveryFixture.tsx", { width: 1000, height: 1000 });
  await app.press("id:chat-send");
  await app.clear("id:chat-input"); await app.type("id:chat-input", "Next draft survives");
  await app.press("id:fixture-reject-send");
  await app.waitFor("id:chat-failed-draft");
  expect(app.value("id:chat-input")).toBe("Next draft survives");
  expect(app.enabled("id:chat-restore-failed")).toBe(false);
  expect(app.enabled("id:chat-send")).toBe(false);
  expect(app.texts()).toContain("Original message before failure");
  await app.clear("id:chat-input");
  await app.press("id:chat-restore-failed");
  expect(app.value("id:chat-input")).toBe("Original message before failure");
  expect(app.count("id:chat-failed-draft")).toBe(0);
  expect(app.enabled("id:chat-send")).toBe(true);
  expect(app.texts()).toContain("send-count:1");
});

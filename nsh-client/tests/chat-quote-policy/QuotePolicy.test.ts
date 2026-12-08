import { expect, test } from "nsh/test";
import { entryTarget, laneKey } from "../../src/features/chat/session";
import { harness, message, targetA, threadOne, threadTwo, upload } from "../chat/harness";

test("writable work threads cannot add unsupported quotes or alter their existing input", async () => {
  const { session, port, state } = harness();
  state.target = threadOne;
  state.messages = [message("thread-source", threadOne.threadId)];
  state.activity.talk = true;
  session.edit(threadOne, { text: "Thread reply", files: [upload] });
  const before = session.draft(threadOne);
  const entry = entryTarget(state.messages[0]);
  expect(session.canQuote(port, threadOne, entry)).toBe(false);
  expect(session.quote(port, threadOne, entry)).toBe(false);
  expect(session.draft(threadOne)).toEqual(before);
  expect(await session.send(port, threadOne, true)).toBe(true);
  expect(state.sent).toEqual([{ target: threadOne, text: "Thread reply", files: [upload], reply: null }]);
});

test("a legacy thread quote stays intact until explicit cancellation, which permits ordinary text sending", async () => {
  const { session, port, state } = harness();
  const quote = { id: "old-thread-entry", author: "user", text: "Saved quoted content" };
  session.restoreDrafts({ version: 1, lanes: [{ key: laneKey(threadOne), text: "Unsent thread text", files: [], reply: quote }] });
  state.target = threadOne;
  const before = session.draft(threadOne);
  expect(session.canSend(port, threadOne, true)).toBe(false);
  expect(await session.send(port, threadOne, true)).toBe(false);
  expect(state.sent.length).toBe(0);
  expect(session.draft(threadOne)).toEqual(before);
  expect(session.editCurrent(port, threadOne, { reply: null })).toBe(true);
  expect(session.draft(threadOne).text).toBe("Unsent thread text");
  expect(await session.send(port, threadOne, true)).toBe(true);
  expect(state.sent[0]).toEqual({ target: threadOne, text: "Unsent thread text", files: [], reply: null });
});

test("thread and incomplete task targets cannot bypass the quote policy through an injected draft", async () => {
  for (const target of [threadOne, { botId: targetA.botId, taskId: "partial-task", epoch: 4 }, { botId: targetA.botId, threadId: "partial-thread", epoch: 5 }]) {
    const { session, port, state } = harness();
    state.target = target;
    state.messages = [message("source", target.threadId ?? target.botId)];
    const quote = { id: "source", author: "user", text: "Existing quote" };
    session.edit(target, { text: "Preserved text", reply: quote });
    expect(session.canQuote(port, target, entryTarget(state.messages[0]))).toBe(false);
    expect(await session.send(port, target, true)).toBe(false);
    expect(state.sent.length).toBe(0);
    expect(session.draft(target).reply).toEqual(quote);
  }
});

test("returning to main chat keeps its supported quote separate from both work-thread drafts", async () => {
  const { session, port, state } = harness();
  const original = entryTarget(state.messages[0]);
  session.edit(targetA, { text: "Main reply" });
  expect(session.canQuote(port, targetA, original)).toBe(true);
  expect(session.quote(port, targetA, original)).toBe(true);
  const main = session.draft(targetA);
  state.target = threadOne;
  state.messages = [message("thread-one", threadOne.threadId)];
  session.edit(threadOne, { text: "First thread" });
  expect(session.quote(port, targetA, original)).toBe(false);
  state.target = threadTwo;
  state.messages = [message("thread-two", threadTwo.threadId)];
  session.edit(threadTwo, { text: "Second thread" });
  expect(session.quote(port, threadTwo, entryTarget(state.messages[0]))).toBe(false);
  expect(session.draft(threadOne).reply).toBe(null);
  expect(session.draft(threadTwo).reply).toBe(null);
  expect(session.draft(targetA)).toEqual(main);
  state.target = { ...targetA, epoch: 6 };
  state.messages = [message()];
  expect(await session.send(port, state.target, true)).toBe(true);
  expect(state.sent[0].reply).toEqual(main.reply);
  expect(session.draft(threadOne).text).toBe("First thread");
  expect(session.draft(threadTwo).text).toBe("Second thread");
});

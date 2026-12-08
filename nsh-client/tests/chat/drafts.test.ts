import { expect, test } from "nsh/test";
import { ChatSession } from "../../src/features/chat/session";
import { harness, sendReceipt, targetA, targetB, threadOne } from "./harness";

test("saved drafts retain independent main and thread lanes", () => {
  const session = new ChatSession();
  session.edit(targetA, { text: "A 草稿", reply: { id: "entry-a", author: "bot-a", text: "引用" } });
  session.edit(targetA, { files: [{ id: "session-upload-a", name: "proposal.txt", size: 12, type: "text/plain" }] });
  session.edit(threadOne, { text: "线程草稿" });
  const restored = new ChatSession();
  restored.restoreDrafts(JSON.parse(JSON.stringify(session.savedDrafts())));
  expect(restored.draft(targetA).text).toBe("A 草稿");
  expect(restored.draft(targetA).files).toEqual([]);
  expect(restored.notice(targetA)).toContain("不会跨应用会话恢复");
  expect(restored.draft(threadOne).text).toBe("线程草稿");
  expect(restored.draft(targetB).text).toBe("");
  expect(restored.draft(targetA).reply?.id).toBe("entry-a");
});

test("late storage restoration never overwrites newly typed text", () => {
  const old = new ChatSession(); old.edit(targetA, { text: "旧草稿" });
  const current = new ChatSession(); current.edit(targetA, { text: "本次新输入" });
  current.restoreDrafts(old.savedDrafts());
  expect(current.draft(targetA).text).toBe("本次新输入");
});

test("restored Unknown locks submission and its eventual proof does not clear a newer draft", async () => {
  const { port, session, state } = harness();
  session.edit(targetA, { text: "重启后的新草稿" });
  session.retainUnconfirmed(targetA, sendReceipt(targetA, "unknown", "durable-1"));
  expect(session.canSend(port, targetA, true)).toBe(false);
  port.reviewSend = async target => sendReceipt(target, "sent", "durable-1");
  await session.reviewSend(port, targetA);
  expect(session.draft(targetA).text).toBe("重启后的新草稿");
  expect(session.sendState(targetA).unknown).toBe(false);
  expect(state.sent.length).toBe(0);
});

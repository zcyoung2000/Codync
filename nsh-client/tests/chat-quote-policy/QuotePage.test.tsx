import { expect, open, test } from "nsh/test";

test("a writable thread's actual message menu disables unsupported quote replies", async () => {
  const app = await open("./QuoteFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:消息操作 thread-source");
  expect(app.enabled("text:引用回复")).toBe(false);
  expect(app.texts().join("\n")).toContain("引用回复");
});

test("the actual composer keeps an old thread quote until cancel and then sends the original text", async () => {
  const app = await open("./QuoteFixture.tsx", { width: 1000, height: 800 });
  expect(app.value("id:chat-input")).toBe("Saved thread response");
  expect(app.enabled("id:chat-send")).toBe(false);
  expect(app.texts().join("\n")).toContain("工作线程不支持引用回复；引用与正文已保留，请取消引用后发送。");
  await app.press("id:chat-cancel-reply");
  expect(app.value("id:chat-input")).toBe("Saved thread response");
  expect(app.enabled("id:chat-send")).toBe(true);
  await app.press("id:chat-send");
  const dispatch = app.texts().find(text => text.startsWith('{"operation":"send"'));
  expect(dispatch ? JSON.parse(dispatch) : null).toEqual({ operation: "send", target: { botId: "bot-a", taskId: "task-1", threadId: "thread-1", epoch: 3 },
    text: "Saved thread response", files: [], reply: null });
  expect(app.value("id:chat-input")).toBe("");
});

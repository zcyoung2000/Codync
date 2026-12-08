import { expect, open, test } from "nsh/test";

test("chat explains missing attachment capability and leaves text sending available", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:Fixture 仅文字");
  await app.waitFor("id:chat-attachment-unavailable", { timeout: 30_000 });
  expect(app.texts()).toContain("当前会话没有附件发送能力证据；添加附件不可用，可继续发送文字。");
  expect(app.enabled("id:chat-attach")).toBe(false);
  await app.type("id:chat-input", "基础文字消息");
  expect(app.enabled("id:chat-send")).toBe(true);
  await app.screenshot("../.nsh/validation-tsx/chat-attachment-unavailable.png");
}, 30_000);

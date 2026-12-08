import { expect, open, test } from "nsh/test";

test("find controls locate real ChatPage text, preserve identity after history and close on conversation change", async () => {
  const app = await open("./FindFixture.tsx", { width: 1000, height: 760 });
  await app.press("id:chat-find-open");
  await app.type("id:chat-find-input", "shared");
  await app.waitFor("text:1 / 3");
  await app.press("id:chat-find-previous");
  await app.waitFor("text:3 / 3");
  await app.press("label:插入更早消息");
  await app.waitFor("text:4 / 4");
  await app.press("id:chat-find-next");
  await app.waitFor("text:1 / 4");
  await app.clear("id:chat-find-input");
  await app.type("id:chat-find-input", "no such phrase");
  await app.waitFor("text:无匹配结果");
  expect(app.enabled("id:chat-find-next")).toBe(false);
  await app.press("label:切换会话");
  expect(app.shows("id:chat-find-bar")).toBe(false);
}, 30_000);

test("native conversation find shortcuts, explicit dismissal and real light and narrow dark rendering", async () => {
  const app = await open("./FindFixture.tsx", { width: 1100, height: 760, colorScheme: "light" });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:chat-find-input");
  await app.type("id:chat-find-input", "shared");
  await app.waitFor("text:1 / 3");
  await app.keyboard.press("mod+g");
  await app.waitFor("text:2 / 3");
  await app.screenshot("../.nsh/validation-tsx/chat-find-light.png");
  await app.setViewport(800, 560);
  await app.setColorScheme("dark");
  await app.screenshot("../.nsh/validation-tsx/chat-find-dark-narrow.png");
  await app.press("id:chat-find-close");
  expect(app.shows("id:chat-find-bar")).toBe(false);
}, 60_000);

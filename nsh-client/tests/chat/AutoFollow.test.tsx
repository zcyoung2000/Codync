import { expect, open, test } from "nsh/test";

test("sending a user message returns the transcript from older history to the latest row", async () => {
  const app = await open("./ChatFixture.tsx", { width: 800, height: 700 });
  await app.scroll("id:chat-messages", -500);
  await app.waitFor("id:chat-latest");
  await app.type("id:chat-input", "发消息后回到最新");
  await app.press("id:chat-send");
  await app.waitFor("text:发消息后回到最新");
  expect(app.shows("id:chat-latest")).toBe(false);
  expect(app.texts().join("\n")).toContain('"text":"发消息后回到最新"');
}, 30_000);

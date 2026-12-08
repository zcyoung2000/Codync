import { expect, open, test } from "nsh/test";

test("retained action capacity explains refusal and disables new queue and stop controls", async () => {
  const app = await open("./ActionCapacityFixture.tsx", { width: 800, height: 800, colorScheme: "light" });
  await app.press("label:加载容量状态");
  await app.waitFor("id:chat-stop", { timeout: 30_000 });
  expect(app.texts().join("\n")).toContain("已保留 128 项待确认的消息操作");
  expect(app.enabled("id:chat-stop")).toBe(false);
  expect(app.enabled("id:chat-steer:new-queued")).toBe(false);
  expect(app.enabled("id:chat-unqueue:new-queued")).toBe(false);
  await app.screenshot("../.nsh/validation-tsx/chat-action-capacity.png");
}, 60_000);

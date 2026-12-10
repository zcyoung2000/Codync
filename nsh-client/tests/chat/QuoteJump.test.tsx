import { expect, open, test } from "nsh/test";

test("opening an unloaded quote reads older history and reaches the exact message", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("text:引用：更早的历史消息");
  await app.waitFor("text:更早的历史消息");
  expect(app.texts()).toContain("loaded-older");
  expect(app.texts()).not.toContain("引用消息尚未载入；可先加载更早消息。");
}, 30_000);

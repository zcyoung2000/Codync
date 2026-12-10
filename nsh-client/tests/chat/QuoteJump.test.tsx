import { expect, open, test } from "nsh/test";

test("opening an unloaded quote reads older history and reaches the exact message", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("text:引用：更早的历史消息");
  await app.waitFor("text:更早的历史消息");
  expect(app.texts()).toContain("history-read:1");
  expect(app.texts()).not.toContain("引用消息尚未载入；可先加载更早消息。");
}, 30_000);

test("quote jump stops at the history boundary without issuing an older-page read", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:Fixture 无更早页");
  await app.press("text:引用：更早的历史消息");
  await app.waitFor("text:引用消息不在可读取的历史范围内。");
  expect(app.texts()).toContain("history-reads:0");
}, 30_000);

test("quote jump stops when a history page makes no progress", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:Fixture 历史无进展");
  await app.press("text:引用：更早的历史消息");
  await app.waitFor("text:历史读取未返回新消息；引用跳转已停止。");
  expect(app.texts()).toContain("history-reads:1");
}, 30_000);

test("quote jump stops after its page cap while older history remains", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:Fixture 历史持续有页");
  await app.press("text:引用：更早的历史消息");
  await app.waitFor("text:引用消息较早；已达到本次自动读取页数上限，请手动继续加载。");
  expect(app.texts()).toContain("history-reads:20");
}, 30_000);

test("quote jump does not continue paging after the conversation target changes", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:Fixture 暂停历史读取");
  await app.press("text:引用：更早的历史消息");
  await app.waitFor("text:history-reads:1");
  await app.press("label:Fixture Bot B");
  await app.press("label:Fixture 释放历史读取");
  await app.waitUntil(() => app.texts().includes("history-reads:1"), { timeout: 30_000 });
  expect(app.texts().join("\n")).toContain("[\"bot-b\",null,null]");
}, 30_000);

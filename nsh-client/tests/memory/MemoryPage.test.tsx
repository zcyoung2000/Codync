import { expect, open, test } from "nsh/test";

test("Memory renders facts, sources, note detail, version metadata and project body", async () => {
  const app = await open("./MemoryFixture.tsx", { platform: "macos", width: 1000, height: 900 });
  await app.waitFor("text:alpha 的事实", { timeout: 30_000 });
  expect(app.texts().join("\n")).toContain("message-bot");
  await app.press("text:查看笔记 topic.md");
  await app.waitFor("text:current", { timeout: 30_000 });
  expect(app.texts().join("\n")).toContain("最多返回 20 个");
  await app.press("text:返回记忆列表");
  await app.press("role:tab[项目记忆]");
  await app.waitFor("text:项目笔记正文", { timeout: 30_000 });
}, 30_000);

test("Memory explains Dreams and shared Harness capability without a false switch", async () => {
  const app = await open("./MemoryFixture.tsx", { platform: "macos", width: 900, height: 900 });
  await app.waitFor("text:alpha 的事实", { timeout: 30_000 });
  await app.press("role:tab[Dreams]");
  await app.press("text:关于 Dreams");
  await app.waitFor("text:只依据你说的话", { timeout: 30_000 });
  await app.press("text:关闭说明");
  await app.press("text:Fixture: shared harness");
  await app.press("role:tab[本 Bot]");
  await app.waitFor("text:Gemini CLI 自己的记忆 · 所有会话共享，不能按 Bot 关闭。", { timeout: 30_000 });
  expect(app.shows("text:Gemini CLI 自己的记忆：关闭")).toBe(false);
}, 30_000);

test("Unknown is shown honestly and retains the shared-setting lock through Bot switches", async () => {
  const app = await open("./MemoryFixture.tsx", { platform: "macos", width: 1000, height: 900 });
  await app.waitFor("text:alpha 的事实", { timeout: 30_000 });
  await app.press("text:Fixture: Unknown");
  await app.press("role:tab[关于你]");
  await app.press("text:使用共享记忆：开启");
  await app.waitFor("text:上次设置结果未知，没有自动重发；请先核对 Host 当前值。", { timeout: 30_000 });
  expect(app.enabled("text:使用共享记忆：开启")).toBe(false);
  await app.press("text:Fixture: beta");
  await app.press("text:Fixture: alpha");
  await app.press("role:tab[关于你]");
  await app.waitFor("text:核对并解除防重锁…", { timeout: 30_000 });
  expect(app.enabled("text:使用共享记忆：开启")).toBe(false);
}, 30_000);

test("empty, error and offline states remain usable without production access", async () => {
  const app = await open("./MemoryFixture.tsx", { platform: "macos", width: 900, height: 900 });
  await app.waitFor("text:alpha 的事实", { timeout: 30_000 });
  await app.press("text:Fixture: empty");
  await app.waitFor("text:这一层尚无记忆或笔记。", { timeout: 30_000 });
  await app.press("text:Fixture: error");
  await app.waitFor("text:Fixture read rejected", { timeout: 30_000 });
  await app.press("text:Fixture: offline");
  await app.waitFor("text:Host 离线", { timeout: 30_000 });
  expect(app.enabled("id:memory-refresh")).toBe(false);
}, 30_000);

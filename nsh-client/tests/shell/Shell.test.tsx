import { expect, open, test } from "nsh/test";

test("roster filters and settings navigation use the TSX shell", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  expect(app.texts()).toContain("Research");
  expect(app.texts()).toContain("Writing");
  await app.type("id:roster-search", "Writing");
  expect(app.count("id:bot-fixture-bot-a")).toBe(0);
  expect(app.count("id:bot-fixture-bot-b")).toBe(1);
  await app.press("id:nav-settings");
  await app.waitFor("text:通用");
  await app.press("label:更新");
  expect(app.texts()).toContain("开发构建");
}, 30_000);

test("a native response from a previous Bot selection is discarded", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("label:测试迟到读取");
  await app.waitFor("text:已拒绝迟到结果");
  expect(app.texts()).not.toContain("错误：接受了迟到结果");
}, 30_000);

test("domain pages expose structured empty states without production services", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("id:nav-network");
  await app.waitFor("text:连接你的电脑");
  await app.press("id:nav-usage");
  await app.waitFor("text:暂无用量信息");
  await app.press("id:nav-extensions");
  await app.waitFor("text:没有可用 Agent");
}, 30_000);

test("global search finds projected Bots and selects the exact result", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("id:open-search-palette");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Writing");
  expect(app.texts()).toContain("Writing");
  expect(app.count("id:search-result-1")).toBe(0);
  await app.press("id:search-result-0");
  await app.waitFor("id:bot-fixture-bot-b");
  expect(app.enabled("id:bot-fixture-bot-b")).toBe(false);
}, 30_000);

test("global search includes the currently loaded Bot thread target", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("id:nav-threads");
  await app.press("id:open-search-palette");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Review");
  await app.waitFor("text:1 项结果");
  await app.waitFor("id:search-result-0");
  expect(app.texts()).toContain("Review notes");
  await app.press("id:search-result-0");
  await app.waitFor("text:正在打开工作线程…");
  expect(app.texts().join("\n")).not.toContain("目标或会话已变化，未切换");
}, 30_000);

test("Cmd-K opens search and composition does not activate a result", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.keyboard.press("mod+k");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Research");
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("enter");
  await app.waitFor("id:bot-fixture-bot-a");
}, 30_000);

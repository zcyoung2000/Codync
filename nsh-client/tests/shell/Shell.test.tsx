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
  await app.waitFor("text:1 项结果");
  expect(app.texts()).toContain("Writing");
  await app.press("id:search-result-0");
  await app.waitFor("text:当前 Bot：Writing");
}, 30_000);

test("global search opens a thread under its exact owning Bot", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("id:nav-threads");
  await app.press("id:open-search-palette");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Writing");
  await app.waitFor("text:1 项结果");
  await app.press("id:search-result-0");
  await app.waitFor("text:当前 Bot：Writing");
  expect(app.texts().join("\n")).not.toContain("目标或会话已变化，未切换");
}, 30_000);

test("mod+k opens search and Enter selects the active result", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.keyboard.press("mod+k");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Research");
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("enter");
  await app.waitFor("id:bot-fixture-bot-a");
}, 30_000);

test("workflow search opens the exact listed workflow", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("id:nav-workflows");
  await app.press("id:open-search-palette");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Welcome");
  await app.waitFor("text:1 项结果");
  await app.press("id:search-result-0");
  await app.waitUntil(() => app.count("text:Welcome flow") >= 2, { timeout: 30_000 });
}, 30_000);

test("search from a non-list page falls back to Bot selection", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("id:nav-settings");
  await app.press("id:open-search-palette");
  await app.waitFor("id:search-palette-input");
  await app.type("id:search-palette-input", "Writing");
  await app.waitFor("text:1 项结果");
  await app.press("id:search-result-0");
  await app.waitFor("text:当前 Bot：Writing");
}, 30_000);

test("an incomplete empty Bot projection is not presented as a genuinely empty roster", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  await app.press("label:模拟截断空 Bot 列表");
  await app.waitFor("text:Bot 列表尚不完整");
  expect(app.texts()).toContain("当前投影被截断或缺少完整列表；暂时无法确认没有匹配的 Bot。请刷新后重试。");
  expect(app.texts()).not.toContain("没有匹配的 Bot");
  expect(app.count("label:重新读取 Bot 列表")).toBe(1);
}, 30_000);

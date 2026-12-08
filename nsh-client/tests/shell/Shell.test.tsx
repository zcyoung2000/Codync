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

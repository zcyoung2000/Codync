import { expect, open, test } from "nsh/test";

test("isolated Host restart restores Bot instructions and workspace settings", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.waitFor("label:切换分组:对话", { timeout: 15000 });
  if (!app.shows("label:选择 Bot:NSH Native QA")) {
    await app.press("label:切换分组:对话");
  }
  await app.waitFor("label:选择 Bot:NSH Native QA", { timeout: 15000 });
  await app.press("label:选择 Bot:NSH Native QA");
  await app.waitFor("label:当前 Bot:NSH Native QA", { timeout: 15000 });
  await app.press("label:聊天操作");
  await app.chooseMenuItem("编辑 Bot");
  await app.keyboard.press("Escape");
  await app.waitFor("text:Bot 设置", { timeout: 15000 });
  const isolatedWorkspace = app.value("label:工作目录");
  if (isolatedWorkspace === null) throw new Error("Bot workspace path is missing");
  expect(isolatedWorkspace.includes("/.codync/bots/")).toBe(true);
  expect(isolatedWorkspace.endsWith("/workspace")).toBe(true);
  expect(app.value("label:名称")).toBe("NSH Native QA");
  expect(app.value("label:指令")).toBe("Use only this isolated workspace.\nDo not run external actions.");
  expect(app.value("label:工作目录")).toBe(isolatedWorkspace);
  expect(app.texts().some((text) => text.includes("权限策略 · 操作前询问"))).toBe(true);
  expect(app.value("label:自定义命令")).toBe("/usr/bin/false");
  await app.screenshot(".nsh/visual/native-bot-settings-restart.png");
}, 30000);

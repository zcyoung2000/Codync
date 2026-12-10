import { expect, open, test } from "nsh/test";
import fixture from "./fixtures/bot-persistence.json";

type PersistenceApp = Awaited<ReturnType<typeof open>>;

async function selectBot(app: PersistenceApp, name: string) {
  await app.waitFor("label:切换分组:对话", { timeout: 30000 });
  if (!app.shows(`label:选择 Bot:${name}`)) {
    await app.press("label:切换分组:对话");
  }
  await app.waitFor(`label:选择 Bot:${name}`, { timeout: 30000 });
  await app.press(`label:选择 Bot:${name}`);
  await app.waitFor(`label:当前 Bot:${name}`, { timeout: 30000 });
}

async function editBot(app: PersistenceApp) {
  await app.press("label:聊天操作");
  await app.chooseMenuItem("编辑 Bot");
  await app.keyboard.press("Escape");
  await app.waitFor("text:Bot 设置", { timeout: 30000 });
}

test("bot persistence: cancel leaves the saved Bot unchanged", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await selectBot(app, fixture.initialName);
  await app.press("label:新建 Bot 或群聊");
  await app.chooseMenuItem("新建 Bot");
  await app.keyboard.press("Escape");
  await app.waitFor("label:名称", { timeout: 30000 });
  await app.type("label:名称", fixture.cancelledName);
  await app.press("label:取消 Bot 表单");
  await app.waitFor(`label:当前 Bot:${fixture.initialName}`, { timeout: 30000 });
  expect(app.shows(`label:选择 Bot:${fixture.cancelledName}`)).toBe(false);
  await editBot(app);
  await app.clear("label:名称");
  await app.type("label:名称", fixture.cancelledName);
  await app.clear("label:指令");
  await app.type("label:指令", fixture.cancelledInstructions);
  await app.press("label:取消 Bot 设置");
  await app.waitFor(`label:当前 Bot:${fixture.initialName}`, { timeout: 30000 });
  await editBot(app);
  expect(app.value("label:名称")).toBe(fixture.initialName);
  expect(app.value("label:指令")).toBe(fixture.initialInstructions);
  await app.press("label:取消 Bot 设置");
}, 90000);

test("bot persistence: save and reopen the same Bot", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await selectBot(app, fixture.initialName);
  await editBot(app);
  await app.clear("label:名称");
  await app.type("label:名称", fixture.savedName);
  await app.clear("label:指令");
  await app.type("label:指令", fixture.savedInstructions);
  await app.press("label:保存 Bot 设置");
  await app.waitFor("text:保存 Bot 设置成功", { timeout: 30000 });
  await app.press("label:取消 Bot 设置");
  await selectBot(app, fixture.savedName);
  await editBot(app);
  expect(app.value("label:名称")).toBe(fixture.savedName);
  expect(app.value("label:指令")).toBe(fixture.savedInstructions);
  expect(app.value("label:自定义命令")).toBe(fixture.command);
  expect(app.value("label:Agent 模式")).toBe(fixture.mode);
  await app.press("label:取消 Bot 设置");
}, 90000);

test("bot persistence: restart reads the saved Bot", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await selectBot(app, fixture.savedName);
  await editBot(app);
  const workspace = app.value("label:工作目录");
  if (workspace === null) throw new Error("Bot workspace path is missing");
  expect(workspace.includes("/.codync/bots/")).toBe(true);
  expect(workspace.endsWith("/workspace")).toBe(true);
  expect(app.value("label:名称")).toBe(fixture.savedName);
  expect(app.value("label:指令")).toBe(fixture.savedInstructions);
  expect(app.value("label:自定义命令")).toBe(fixture.command);
  expect(app.value("label:Agent 模式")).toBe(fixture.mode);
  await app.screenshot(".nsh/visual/native-bot-persistence-restart.png");
}, 60000);

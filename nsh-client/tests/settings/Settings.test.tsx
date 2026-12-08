import { expect, open, test } from "nsh/test";

test("login item settings report loading, recover read errors and retain write uncertainty", async () => {
  const loading = await open("./SettingsLoading.tsx", { width: 1200, height: 800 });
  await loading.waitFor("text:正在读取登录启动状态…", { timeout: 30_000 });
  expect(loading.texts()).toContain("登录时打开");
  await loading.screenshot("../.nsh/validation-tsx/settings-login-loading.png");

  const readError = await open("./SettingsReadError.tsx", { width: 1200, height: 800 });
  await readError.waitFor("text:登录启动状态未确认。", { timeout: 30_000 });
  expect(readError.texts()).toContain("隔离读取被拒绝");
  expect(readError.texts()).toContain("重试读取");
  await readError.screenshot("../.nsh/validation-tsx/settings-login-read-error.png");
  await readError.press("label:重试读取");
  await readError.waitFor("text:登录时打开：未启用", { timeout: 30_000 });
  expect(readError.texts()).not.toContain("重试读取");

  const writeError = await open("./SettingsWriteError.tsx", { width: 1200, height: 800 });
  await writeError.waitFor("text:登录时打开：已启用", { timeout: 30_000 });
  await writeError.press("label:登录时打开");
  await writeError.waitFor("text:登录启动状态未确认：隔离写入被拒绝", { timeout: 30_000 });
  expect(writeError.texts()).toContain("登录启动状态未确认。");
  await writeError.screenshot("../.nsh/validation-tsx/settings-login-write-error.png");
  await writeError.press("label:重试读取");
  await writeError.waitFor("text:登录时打开：已启用", { timeout: 30_000 });
  expect(writeError.texts()).not.toContain("登录启动状态未确认。");
}, 120_000);

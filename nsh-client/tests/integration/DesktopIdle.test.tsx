import { expect, open, test } from "nsh/test";

test("product TSX entry mounts the real idle Session and navigates without connecting", async () => {
  const app = await open("../../App.tsx", { width: 1200, height: 800, colorScheme: "light", storage: { "codync.preferences.v1": JSON.stringify({ appearance: "system", notifyReplies: false, activityWindow: false }) } });
  await app.waitFor("id:codync-shell", { timeout: 30_000 });
  await app.waitFor("text:连接你的电脑", { timeout: 30_000 });
  expect(app.texts()).not.toContain("Host 已连接");
  await app.screenshot("../.nsh/validation-tsx/desktop-idle-light.png");
  await app.press("id:nav-computers");
  await app.waitFor("text:This Mac", { timeout: 30_000 });
  expect(app.texts()).toContain("连接本机 Host");
  expect(app.texts()).not.toContain("Host 已连接");
  await app.screenshot("../.nsh/validation-tsx/desktop-idle-computers.png");
  await app.press("id:nav-settings");
  await app.waitFor("text:外观", { timeout: 30_000 });
  await app.setViewport(800, 560);
  await app.setColorScheme("dark");
  await app.screenshot("../.nsh/validation-tsx/desktop-idle-settings-narrow.png");
}, 90_000);

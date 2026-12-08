import { expect, open, test } from "nsh/test";

test("capture real rendered TSX shell and domain views", async () => {
  const app = await open("./ShellFixture.tsx", { width: 1200, height: 800 });
  expect(app.texts()).toContain("隔离 Shell fixture · 无 Host 网络");
  await app.screenshot("../.nsh/validation-tsx/shell.png");
  await app.press("id:nav-settings");
  await app.waitFor("text:外观");
  await app.screenshot("../.nsh/validation-tsx/settings.png");
  await app.press("id:nav-network");
  await app.waitFor("text:连接你的电脑");
  await app.screenshot("../.nsh/validation-tsx/network.png");
}, 60_000);

test("capture the TSX shell in dark appearance at minimum width", async () => {
  const app = await open("./ShellFixture.tsx", { width: 800, height: 560, storage: { "codync.preferences.v1": JSON.stringify({ appearance: "dark" }) } });
  await app.waitFor("text:隔离 Shell fixture · 无 Host 网络");
  await app.screenshot("../.nsh/validation-tsx/shell-dark-narrow.png");
  await app.press("id:nav-settings");
  await app.waitFor("text:外观");
  await app.screenshot("../.nsh/validation-tsx/settings-dark-narrow.png");
}, 60_000);

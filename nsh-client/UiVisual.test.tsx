import { expect, open, test } from "nsh/test";

test("capture isolated NSH main routes for visual review", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.screenshot(".nsh/visual/nsh-01-bots.png");

  const routes = [
    ["Threads", "nsh-02-threads.png"],
    ["Workflows", "nsh-03-workflows.png"],
    ["Computers", "nsh-07-computers.png"],
    ["Network", "nsh-08-network.png"],
    ["Settings", "nsh-09-settings.png"],
    ["Extensions", "nsh-10-extensions.png"],
    ["Usage", "nsh-11-usage.png"],
    ["账户", "nsh-04-account.png"],
    ["手机配对", "nsh-05-pairing.png"],
    ["Cloud / Relay", "nsh-06-cloud-relay.png"],
  ];

  for (const [route, image] of routes) {
    await app.press("Bots");
    if (["账户", "手机配对", "Cloud / Relay"].includes(route)) {
      await app.press("电脑与连接菜单");
      await app.chooseMenuItem(route);
    } else if (route !== "Bots") await app.press(route);
    await app.screenshot(`.nsh/visual/${image}`);
  }
  expect(app.texts()).toContain("Cloud / Relay 与加密通道");
  await app.press("打开远程对话");
  expect(app.texts()).toContain("未连接；请先在 Cloud / Relay 选择电脑");
  await app.screenshot(".nsh/visual/remote-conversation-offline.png");
});

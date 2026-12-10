import { expect, open, test } from "nsh/test";

test("offline settings scene renders instructions, permission and agent mode separately", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.waitFor("text:Bot 设置", { timeout: 15000 });
  expect(app.value("label:名称")).toBe("NSH Settings QA");
  expect(app.value("label:指令")).toBe(
    "Use only the isolated workspace.\nKeep changes scoped to this Bot.",
  );
  expect(app.value("label:Agent 模式")).toBe("auto");
  expect(app.texts()).toContain("Host permission · ask ▾");
  expect(app.texts()).toContain("Host permission 与 Agent 模式分开保存；模式值保持原样。");
  expect(app.shows("label:保存 Bot 设置")).toBe(false);
  await app.screenshot(".nsh/visual/native-bot-settings-current.png");
}, 30000);

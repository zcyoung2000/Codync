import { expect, open, test } from "nsh/test";

// Run only against a temporary official Host with CODYNC_URL/CODYNC_TOKEN_FILE set.
test.skip("live official Host: chat and thread send through the native UI", async () => {
  const app = await open(".", { platform: "macos", width: 1280, height: 900 });
  await app.waitUntil(
    () => app.texts().some((value) => value.startsWith("Host 已连接")),
    { timeout: 15000 },
  );
  await app.waitFor("NSH UI E2E Bot", { timeout: 15000 });
  await app.press("NSH UI E2E Bot");

  await app.type(
    "text:给 Bot 发送消息…（支持 Markdown、附件、审批和排队消息）",
    "NSH UI live chat probe",
  );
  await app.press("发送消息");
  await app.waitFor("NSH UI live chat probe", { timeout: 10000 });

  await app.press("打开线程");
  await app.type("text:描述要委派的工作…", "NSH UI live thread root");
  await app.press("启动新线程");
  await app.waitFor("NSH UI live thread root", { timeout: 22000 });
  await app.waitFor("发送到此线程…", { timeout: 5000 });

  await app.type("text:发送到此线程…", "NSH UI live thread reply");
  await app.press("发送线程消息");
  await app.waitFor("NSH UI live thread reply", { timeout: 10000 });

  await app.press("打开聊天");
  await app.waitFor("NSH UI live chat probe", { timeout: 5000 });
  expect(app.texts()).toContain("NSH UI live chat probe");
});

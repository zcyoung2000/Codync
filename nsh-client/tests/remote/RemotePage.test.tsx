import { expect, open, test } from "nsh/test";

test("account screen renders identity and cancellation leaves deletion unsubmitted", async () => {
  const app = await open("./RemoteFixture.tsx", { platform: "macos", width: 1100, height: 900 });
  await app.waitFor("text:fixture@example.invalid", { timeout: 30_000 });
  await app.press("text:删除账户…");
  await app.waitFor("text:永久删除当前账户、电脑列表及所有通过账户授权的设备访问。电脑仍保留 Bot 和对话。这项操作无法撤销。", { timeout: 30_000 });
  await app.press("text:取消");
  expect(app.texts().join("\n")).toContain("fixture@example.invalid");
  expect(app.texts().join("\n")).toContain("Fixture mutations: 0");
  await app.press("text:Fixture: signed out");
  await app.waitFor("text:使用 GitHub 登录", { timeout: 30_000 });
  expect(app.enabled("text:使用 GitHub 登录")).toBe(true);
}, 60_000);

test("SSH editor validates host before saving and host-key trust requires explicit confirmation", async () => {
  const app = await open("./RemoteFixture.tsx", { platform: "macos", width: 1100, height: 900 });
  await app.waitFor("text:fixture@example.invalid", { timeout: 30_000 });
  await app.press("role:tab[SSH]");
  await app.waitFor("text:SHA256:fixture-fingerprint", { timeout: 30_000 });
  await app.press("text:信任 fixture-linux 并连接…");
  await app.waitFor("text:确认 SSH 操作", { timeout: 30_000 });
  await app.press("text:取消");
  await app.press("text:添加 SSH 电脑…");
  await app.type("id:remote-ssh-host", "-unsafe");
  await app.press("text:保存并连接 SSH");
  await app.waitFor("text:请使用 SSH 别名或主机名，只能含字母、数字、点、短横线和下划线。", { timeout: 30_000 });
  await app.press("text:取消");
  expect(app.texts().join("\n")).toContain("SHA256:fixture-fingerprint");
}, 60_000);

test("Unknown blocks destructive repeats and receipt reconciliation never resends", async () => {
  const app = await open("./RemoteFixture.tsx", { platform: "macos", width: 1100, height: 900 });
  await app.waitFor("text:fixture@example.invalid", { timeout: 30_000 });
  await app.press("text:Fixture: Unknown");
  await app.press("role:tab[Codync Cloud]");
  await app.waitFor("text:Fixture Cloud", { timeout: 30_000 });
  await app.press("text:删除云电脑 Fixture Cloud…");
  await app.press("text:确认云电脑操作");
  await app.waitFor("text:上次操作结果未知，没有自动重发。", { timeout: 30_000 });
  expect(app.enabled("text:删除云电脑 Fixture Cloud…")).toBe(false);
  await app.press("text:Fixture: settled receipt");
  await app.press("text:核对原操作回执");
  await app.waitFor("text:删除云电脑已由原回执确认。", { timeout: 30_000 });
  expect(app.enabled("text:删除云电脑 Fixture Cloud…")).toBe(true);
}, 60_000);

test("provider quota and host offline gate only their own operations", async () => {
  const app = await open("./RemoteFixture.tsx", { platform: "macos", width: 1100, height: 900 });
  await app.waitFor("text:fixture@example.invalid", { timeout: 30_000 });
  await app.press("text:Fixture: Host offline");
  await app.press("role:tab[电脑访问]");
  await app.waitFor("text:电脑未连接", { timeout: 30_000 });
  expect(app.enabled("text:生成手机配对码")).toBe(false);
  await app.press("text:Fixture: quota");
  await app.press("role:tab[Codync Cloud]");
  await app.press("text:新建云电脑…");
  await app.waitFor("text:已达到 1 台额度，请先删除一台再创建。", { timeout: 30_000 });
  expect(app.enabled("text:创建云电脑")).toBe(false);
}, 60_000);

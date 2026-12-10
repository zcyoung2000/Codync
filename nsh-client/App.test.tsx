// NSH's headless runner exercises the Rust desktop root in this compatibility test.
import { expect, open, test } from "nsh/test";

test("account screen reports the isolated, unconfigured state without claiming a login", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.press("电脑与连接菜单");
  await app.chooseMenuItem("账户");
  const texts = app.texts();
  expect(texts).toContain("登录状态");
  expect(texts).toContain("未初始化");
  expect(texts).toContain("Apple 登录（未配置）");
});

test("phone pairing screen reports the isolated Host as disconnected and shows no fake QR", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.press("电脑与连接菜单");
  await app.chooseMenuItem("手机配对");
  const texts = app.texts();
  expect(texts).toContain("尚未生成配对码");
  expect(texts).toContain("Host 未连接，暂不能生成配对码");
  expect(texts).toContain("NSH 与真实 iPhone 的扫码、审批、密钥校验、加密请求、重连和撤销仍需实机验收；页面状态不会代替该验收。");
  expect(texts).not.toContain("已配对");
});

test("cloud page exposes the unfinished sync boundary instead of claiming phone chat works", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.press("电脑与连接菜单");
  await app.chooseMenuItem("Cloud / Relay");
  const texts = app.texts();
  expect(texts).toContain("未连接远程电脑");
  expect(texts).toContain("Host 监听范围未知；可能由外部进程管理，NSH 不会修改它");
  expect(texts).toContain("Cloud / Relay 与加密通道");
  expect(texts).not.toContain("已建立加密通道");
});

test("extensions and usage navigation entries render migrated pages with honest offline states", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });

  await app.press("Extensions");
  let texts = app.texts();
  expect(texts).toContain("Extensions");
  expect(texts).toContain("Agents");
  expect(texts).toContain("Connectors");
  expect(texts).toContain("Skills");
  expect(texts).toContain("保存网站/应用登录凭证（Credential Logins）");
  expect(app.enabled("label:保存登录凭证到 Host 钥匙串")).toBe(false);
  expect(app.enabled("label:刷新 Credential Logins 列表")).toBe(false);
  expect(texts).toContain("Agents & Login Profiles");
  expect(app.enabled("label:从 Host 读取 backends 与 loginProfiles")).toBe(false);
  expect(app.enabled("label:Agent PTY 安装向导暂不可用")).toBe(false);

  await app.press("label:扩展标签:Connectors");
  expect(app.texts()).toContain("添加自定义 Connector");
  expect(app.enabled("label:安装自定义 Connector")).toBe(false);
  expect(app.texts()).toContain("本机 Host 未连接；连接后可浏览并安装 Connectors。");

  await app.press("label:扩展标签:Skills");
  expect(app.texts()).toContain("编写自定义 Skill");
  expect(app.enabled("label:创建并安装自定义 Skill")).toBe(false);
  expect(app.texts()).toContain("本机 Host 未连接；连接后可读取与安装 Skills。");

  await app.press("Usage");
  texts = app.texts();
  expect(texts).toContain("Usage");
  expect(texts).toContain("本机 Host 未连接；连接后可读取各 Agent Provider 的实时用量与重置时间。");
});

test("computers, network, settings, details panel and account popover render migrated UI with honest disabled states", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });

  await app.press("Computers");
  let texts = app.texts();
  expect(texts).toContain("Computers & devices");
  expect(texts).toContain("This Mac（本机 Host）");
  expect(texts).toContain("Over SSH");
  expect(texts).toContain("Codync Cloud");
  expect(texts).toContain("扫描 ~/.ssh/config");
  expect(texts).toContain("保存 SSH 配置");

  await app.press("Network");
  texts = app.texts();
  expect(texts).toContain("Network");
  expect(texts).toContain("Connect your computers so bots on one can message bots on another.");
  expect(texts).toContain("创建或加入网络");
  expect(app.enabled("label:创建 codync-network")).toBe(false);
  expect(app.enabled("label:通过邀请码加入网络")).toBe(false);

  await app.press("Settings");
  texts = app.texts();
  expect(texts).toContain("Personal");
  expect(texts).toContain("This Mac");
  expect(texts).toContain("General");
  expect(texts).toContain("外观与偏好（本地持久化）");
  expect(texts).toContain("13 px");
  await app.press("label:增大对话字号");
  expect(app.texts()).toContain("14 px");
  await app.press("label:切换外观主题");
  expect(app.texts()).toContain("浅色（Light）");

  await app.press("label:设置:Voice chat");
  expect(app.texts()).toContain("语音引擎与密钥");
  await app.press("label:设置:Computer access");
  expect(app.texts()).toContain("本机访问规则");
  await app.press("label:设置:Updates");
  expect(app.texts()).toContain("NSH 客户端版本");

  await app.press("Bots");
  await app.press("label:聊天操作");
  await app.chooseMenuItem("执行记录 / Trace");
  expect(app.texts()).toContain("Full Conversation / Trace");
  await app.keyboard.press("Escape");
  await app.press("label:聊天操作");
  await app.chooseMenuItem("切换 Bot 详情面板");
  texts = app.texts();
  expect(texts).toContain("Details");
  expect(texts).toContain("Library");
  expect(texts).toContain("Memory");
  expect(texts).toContain("请先选择一个 Bot 查看详情。");

  await app.press("Bots");
  await app.press("label:切换侧边栏");
  expect(app.shows("label:Bot侧栏")).toBe(false);
  await app.press("label:切换侧边栏");
  expect(app.shows("label:Bot侧栏")).toBe(true);
  await app.press("Account");
  expect(app.texts()).toContain("查看账户状态");

  await app.press("label:打开全局搜索面板");
  expect(app.texts()).toContain("页面 · Workflows（工作流）");
  await app.press("label:搜索结果:页面 · Workflows（工作流）");
  expect(app.texts()).toContain("工作流");
});

test("renders the NSH desktop shell with the primary Bot roster and chat controls", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  const texts = app.texts();
  expect(texts).not.toContain("Codync");
  expect(texts).toContain("对话");
  expect(app.shows("label:展开 Bot 搜索")).toBe(true);
  expect(app.shows("label:窗口工具栏")).toBe(false);
  expect(app.shows("label:后退")).toBe(false);
  expect(app.shows("label:前进")).toBe(false);
  await app.press("label:展开 Bot 搜索");
  expect(app.shows("label:搜索 Bot")).toBe(true);
  expect(texts).not.toContain("账号与设备");
  await app.press("新建 Bot 或群聊");
  const menu = app.menu() ?? [];
  expect(menu.find((item) => item.label === "新建 Bot")?.disabled).toBe(true);
  expect(menu.find((item) => item.label === "新建群聊")?.disabled).toBe(true);
  await app.closeMenu();
  expect(app.count("text:＋")).toBeGreaterThan(0);
  expect(texts).not.toContain("Count: 0");
});

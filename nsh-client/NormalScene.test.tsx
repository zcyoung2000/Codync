// Visual fixture ONLY: genuine isolated Host/ACP transport, deterministic replies/artwork.
// Run through tools/isolated-nsh.py python3 tools/visual-chat-qa.py.
import { expect, open, test } from "nsh/test";

test("normal bilingual visual fixture: proportions, Markdown, code and full-size image", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.waitFor("label:选择 Bot:Mira", { timeout: 15000 });
  await app.press("label:选择 Bot:Mira");
  await app.waitUntil(() => app.texts().some((text) => text.includes("320 × 200")), { timeout: 15000 });
  expect(app.texts().some((text) => text.includes("fixture · 非模型"))).toBe(true);
  expect(app.shows("label:停止 Bot")).toBe(false);
  if (app.shows("label:关闭状态提示")) await app.press("label:关闭状态提示");
  expect((app.layout("label:原生窗口标题区")?.height ?? 0) >= 46).toBe(true);
  expect(app.shows("label:窗口工具栏")).toBe(false);
  expect(app.shows("label:后退")).toBe(false);
  expect(app.shows("label:前进")).toBe(false);
  expect(app.layout("label:导航轨")?.width).toBe(64);
  expect(app.layout("label:Bot侧栏")?.width).toBe(264);
  expect((app.layout("label:聊天输入区")?.height ?? 1000) < 100).toBe(true);
  expect(app.layout("label:聊天输入区")?.width).toBe(792);
  expect((app.layout("label:聊天输入区")?.x ?? 0) - (app.layout("label:聊天消息列表")?.x ?? 0)).toBe(14);
  expect((app.layout("label:聊天消息列表")?.height ?? 0) > 580).toBe(true);
  await app.scroll("label:聊天消息列表", 10000);
  await app.press("label:预览图片附件");
  await app.waitFor("label:图片附件预览", { timeout: 15000 });
  // Preview completion follows the tail; wait for the layout after decoded image insertion.
  await app.waitUntil(() => app.layout("label:图片附件预览")?.clipped === false, { timeout: 5000 });
  const image = app.layout("label:图片附件预览");
  expect(image?.width).toBe(320);
  expect(image?.height).toBe(200);
  console.log("NORMAL_SCENE_LAYOUT " + JSON.stringify({
    fixture: true, realModel: false, nativeTitleBar: app.layout("label:原生窗口标题区"),
    rail: app.layout("label:导航轨"), roster: app.layout("label:Bot侧栏"),
    composer: app.layout("label:聊天输入区"), input: app.layout("label:消息输入"),
    conversation: app.layout("label:聊天消息列表"), image,
  }));
  await app.hover("label:原生窗口标题区");
  await app.screenshot(".nsh/visual/normal-scene-image.png");
  await app.scroll("label:聊天消息列表", -10000);
  await app.screenshot(".nsh/visual/normal-scene-typography.png");
  await app.scroll("label:聊天消息列表", 10000);
  await app.type("label:消息输入", "第一行 · First line\n第二行 · Second line\n第三行 · Third line\n第四行 · Fourth line");
  await app.waitUntil(() => (app.layout("label:消息输入")?.height ?? 0) > 60, { timeout: 5000 });
  await app.screenshot(".nsh/visual/normal-scene-multiline.png");
  await app.clear("label:消息输入");
  await app.waitUntil(() => (app.layout("label:聊天输入区")?.height ?? 1000) < 100, { timeout: 5000 });
  await app.press("label:展开 Bot 搜索");
  await app.type("label:搜索 Bot", "Mira");
  expect(app.shows("label:选择 Bot:Scout")).toBe(false);
  expect(app.shows("label:当前 Bot:Mira")).toBe(true);
  await app.press("label:展开 Bot 搜索");
  expect(app.shows("label:选择 Bot:Scout")).toBe(true);
}, 45000);

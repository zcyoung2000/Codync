// Real installed Pi + authenticated model, only inside tools/pi-agent-probe.py --host --ui.
import { expect, open, test } from "nsh/test";

test("real model: native Composer, live reply and continuous history", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.waitFor("label:选择 Bot:NSH Real Pi QA", { timeout: 15000 });
  await app.press("label:选择 Bot:NSH Real Pi QA");
  const continuousReply = () => app.texts().some((t) => /^NSH_PI_HOST_OK[.。]?\s+SECOND[.。]?$/.test(t.trim()));
  await app.waitUntil(continuousReply, { timeout: 15000 });
  await app.waitUntil(() => app.texts().some((t) => t.includes("GPT-6.1 Sol")), { timeout: 15000 });
  const choose = async (label: string) => { await app.chooseMenuItem(label); await app.keyboard.press("Escape"); };
  await app.press("label:Agent 与模型设置");
  await choose("magpie/GPT-6.1 Sol · 星驰");
  await app.waitFor("text:更新模型设置成功", { timeout: 10000 });
  await app.press("label:Agent 与模型设置");
  await choose("Thinking > Thinking: high");
  await app.waitFor("text:更新模型设置成功", { timeout: 10000 });
  await app.screenshot(".nsh/visual/core-real-chat-compact.png");
  await app.type("label:消息输入", "第一行\n第二行\n第三行\n第四行");
  await app.waitUntil(() => app.value("label:消息输入") === "第一行\n第二行\n第三行\n第四行");
  await app.screenshot(".nsh/visual/core-real-composer-grown.png");
  await app.clear("label:消息输入");
  await app.type("label:消息输入", "Use the chat send_message tool to send exactly NSH_NATIVE_REAL_REPLY.");
  await app.press("label:发送消息");
  await app.waitUntil(() => app.value("label:消息输入") === "", { timeout: 15000 });
  await app.waitUntil(() => app.texts().some((t) => t.trim().replace(/[.。!！]+$/, "") === "NSH_NATIVE_REAL_REPLY"), { timeout: 70000 });
  await app.waitUntil(() => !app.shows("label:停止 Bot"), { timeout: 20000 });
  await app.screenshot(".nsh/visual/core-real-chat-reply.png");
  expect(continuousReply()).toBe(true);
}, 90000);

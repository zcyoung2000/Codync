// Deterministic ACP fixture; real Host/native UI, NOT real model output.
import { expect, open, test } from "nsh/test";

test("controlled ACP: streaming, queue, cancel and approvals", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800 });
  await app.waitFor("label:选择 Bot:NSH Controlled QA", { timeout: 15000 });
  await app.press("label:选择 Bot:NSH Controlled QA");
  const send = async (text: string) => {
    await app.type("label:消息输入", text);
    await app.press("label:发送消息");
    await app.waitUntil(() => app.value("label:消息输入") === "", { timeout: 10000 });
  };
  const received = async (text: string) => {
    await app.waitUntil(() => app.texts().some((t) => t.trim() === text), { timeout: 30000 });
    await app.waitUntil(() => !app.shows("label:停止 Bot"), { timeout: 10000 });
  };
  await send("NSH_MODEL");
  await received("NSH_MODEL_OK model=qa-small thinking=low");
  expect(app.shows("label:撤回排队消息")).toBe(false);
  await app.press("label:聊天操作");
  await app.chooseMenuItem("执行记录 / Trace");
  await app.keyboard.press("Escape");
  await app.screenshot(".nsh/visual/core-controlled-trace-open.png");
  await app.waitFor("label:关闭 Trace 抽屉", { timeout: 5000 });
  await send("NSH_LONG_CANCEL");
  await app.waitUntil(() => app.texts().some((t) => t.includes("NSH_STREAM_4")), { timeout: 15000 });
  await app.type("label:消息输入", "NSH_QUEUED_CANCEL");
  await app.waitUntil(() => app.texts().some((t) => t.includes("NSH_STREAM_6")), { timeout: 5000 });
  expect(app.value("label:消息输入")).toBe("NSH_QUEUED_CANCEL");
  await app.screenshot(".nsh/visual/core-controlled-stream.png");
  await app.press("label:发送消息");
  await app.waitFor("label:撤回排队消息", { timeout: 10000 });
  await app.press("label:撤回排队消息");
  await app.waitUntil(() => !app.shows("label:撤回排队消息"), { timeout: 10000 });
  await app.press("label:停止 Bot");
  await app.waitUntil(() => !app.shows("label:停止 Bot"), { timeout: 10000 });
  await app.press("label:关闭 Trace 抽屉");
  await send("NSH_LONG_DRAIN");
  await app.waitFor("label:停止 Bot", { timeout: 10000 });
  await send("NSH_QUEUED_DRAIN");
  await app.waitFor("label:撤回排队消息", { timeout: 10000 });
  await received("NSH_QUEUED_DRAIN_DONE");
  await send("NSH_APPROVE");
  await app.waitFor("text:NSH controlled approval (no command executes)", { timeout: 15000 });
  await app.screenshot(".nsh/visual/core-controlled-approval.png");
  await app.press("允许一次");
  await received("NSH_APPROVAL_ALLOWED");
  await send("NSH_DENY");
  await app.waitFor("拒绝", { timeout: 15000 });
  await app.press("拒绝");
  await received("NSH_APPROVAL_DENIED");
  await app.screenshot(".nsh/visual/core-controlled-complete.png");
}, 90000);

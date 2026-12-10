import { expect, open, test } from "nsh/test";

test("real ChatPage composer preserves drafts across Bot and thread target changes", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.type("id:chat-input", "Bot A 未发送草稿");
  await app.press("label:Fixture Bot B");
  await app.type("id:chat-input", "Bot B 草稿");
  await app.press("label:Fixture Bot A");
  expect(app.value("id:chat-input")).toBe("Bot A 未发送草稿");
  await app.press("label:Fixture 线程一");
  await app.type("id:chat-input", "线程独立草稿");
  await app.press("label:Fixture Bot A");
  expect(app.value("id:chat-input")).toBe("Bot A 未发送草稿");
  await app.press("label:Fixture 线程一");
  expect(app.value("id:chat-input")).toBe("线程独立草稿");
}, 30_000);

test("real message menu reply uses the actual entry and sends a bound quote", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:消息操作 latest-message");
  await app.press("text:引用回复");
  await app.type("id:chat-input", "引用回答");
  await app.press("id:chat-send");
  const texts = app.texts().join("\n");
  expect(texts).toContain('"botId":"bot-a"');
  expect(texts).toContain('"id":"latest-message"');
  expect(texts).toContain('"text":"引用回答"');
}, 30_000);

test("verified image attachments expand inline and collapse without rendering unchecked data", async () => {
  const app = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await app.press("id:chat-attachment-open:fixture-image");
  await app.waitFor("id:chat-attachment-inline-image", { timeout: 30_000 });
  expect(app.texts().join("\n")).toContain("fixture.png");
  await app.press("id:chat-attachment-open:fixture-image");
  expect(app.shows("id:chat-attachment-inline-image")).toBe(false);
}, 30_000);

test("real message menu creates a new thread with the exact loaded quote", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("label:消息操作 latest-message");
  await app.press("text:从此消息创建工作线程…");
  await app.type("id:chat-new-thread-instruction", "继续分析这条消息");
  await app.screenshot("../.nsh/validation-tsx/chat-thread-quote.png");
  await app.setViewport(800, 560);
  expect(app.enabled("text:创建线程")).toBe(true);
  await app.screenshot("../.nsh/validation-tsx/chat-thread-quote-narrow.png");
  await app.press("text:创建线程");
  const texts = app.texts().join("\n");
  expect(texts).toContain('"operation":"createThreadFromEntry"');
  expect(texts).toContain('"id":"latest-message"');
  expect(texts).toContain('"instruction":"继续分析这条消息"');
  expect(texts).toContain("最后一条可引用消息");
}, 30_000);

test("readonly thread keeps native input readonly and send and attachment controls disabled", async () => {
  const app = await open("./ChatFixture.tsx", { width: 800, height: 800 });
  await app.press("label:Fixture 只读线程");
  expect(app.enabled("id:chat-send")).toBe(false);
  expect(app.enabled("id:chat-attach")).toBe(false);
  expect(app.texts().join("\n")).toContain("此工作线程只读");
}, 30_000);

test("streaming queue and stop use actual ChatPage controls with a fake port only", async () => {
  const app = await open("./ChatFixture.tsx", { width: 800, height: 900 });
  await app.press("label:Fixture 流式与队列");
  await app.waitFor("id:chat-queue");
  await app.type("id:chat-input", "下一条消息");
  await app.press("id:chat-send");
  expect(app.texts().join("\n")).toContain('"text":"下一条消息"');
  await app.press("id:chat-stop");
  expect(app.texts().join("\n")).toContain('"operation":"stop"');
}, 30_000);

test("composer submits with Return and preserves Shift-Return line breaks", async () => {
  const app = await open("./ChatFixture.tsx", { width: 800, height: 800 });
  await app.type("id:chat-input", "第一行");
  await app.keyboard.press("shift+enter");
  await app.type("id:chat-input", "第二行");
  expect(app.value("id:chat-input")).toBe("第一行\n第二行");
  await app.submit("id:chat-input");
  expect(app.texts().join("\n")).toContain('"operation":"send"');
  expect(app.texts().join("\n")).toContain('"text":"第一行\\n第二行"');
}, 30_000);

test("group composer offers configured members and Return selects before sending", async () => {
  const app = await open("./ChatFixture.tsx", { width: 800, height: 800 });
  await app.press("label:Fixture 群聊");
  await app.type("id:chat-input", "请看一下 @a");
  expect(app.shows("label:@Alan Turing")).toBe(true);
  expect(app.texts().join("\n")).toContain("Fixture 编码 Bot");
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("enter");
  expect(app.value("id:chat-input")).toBe("请看一下 @Alan Turing ");
  expect(app.texts().join("\n")).not.toContain('"operation":"send"');
  await app.submit("id:chat-input");
  expect(app.texts().join("\n")).toContain('"operation":"send"');
  expect(app.texts().join("\n")).toContain('"text":"请看一下 @Alan Turing "');
}, 30_000);

test("group mention Tab picks, Escape dismisses until the draft changes, and stale scopes show no members", async () => {
  const app = await open("./ChatFixture.tsx", { width: 800, height: 800 });
  await app.press("label:Fixture 群聊");
  await app.type("id:chat-input", "@al");
  await app.keyboard.press("tab");
  expect(app.value("id:chat-input")).toBe("@Alan Turing ");
  await app.clear("id:chat-input");
  await app.type("id:chat-input", "@al");
  await app.keyboard.press("escape");
  expect(app.shows("id:chat-mention-suggestions")).toBe(false);
  await app.type("id:chat-input", "a");
  expect(app.shows("id:chat-mention-suggestions")).toBe(true);
  await app.press("label:Fixture Bot B");
  await app.type("id:chat-input", "@al");
  expect(app.shows("id:chat-mention-suggestions")).toBe(false);
  await app.press("label:Fixture 线程一");
  await app.type("id:chat-input", "@al");
  expect(app.shows("id:chat-mention-suggestions")).toBe(false);
}, 30_000);

test("narrow TSX fixture preserves the long-content controls for later visual inspection", async () => {
  const app = await open("./ChatFixture.tsx", { width: 520, height: 900 });
  await app.type("id:chat-input", "第一行\n第二行\n第三行\n第四行\n第五行\n第六行");
  expect(app.enabled("id:chat-send")).toBe(true);
  expect(app.value("id:chat-input")).toContain("第六行");
}, 30_000);

test("actual composer accessory appends fake recognition data without sending", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.type("id:chat-input", "已有草稿");
  await app.press("id:fixture-dictation-capture");
  await app.press("id:fixture-dictation-complete");
  expect(app.value("id:chat-input")).toBe("已有草稿\n假识别文本");
  expect(app.texts().join("\n")).toContain("accepted: 假识别文本");
  expect(app.texts().join("\n").includes('"operation":"send"')).toBe(false);
}, 30_000);

test("actual composer accessory preserves edits made after fake recognition started", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.press("id:fixture-dictation-capture");
  await app.type("id:chat-input", "用户中途编辑");
  await app.press("id:fixture-dictation-complete");
  expect(app.value("id:chat-input")).toBe("用户中途编辑");
  expect(app.texts().join("\n")).toContain("rejected: 假识别文本已保留，未写入");
}, 30_000);

test("actual composer rejects old accessory callbacks after switching target and returning", async () => {
  const app = await open("./ChatFixture.tsx", { width: 1000, height: 800 });
  await app.type("id:chat-input", "A 保存草稿");
  await app.press("id:fixture-dictation-capture");
  await app.press("label:Fixture Bot B");
  await app.press("id:fixture-dictation-complete");
  expect(app.value("id:chat-input")).toBe("");
  await app.press("label:Fixture Bot A");
  await app.press("id:fixture-dictation-complete");
  expect(app.value("id:chat-input")).toBe("A 保存草稿");
  expect(app.texts().join("\n")).toContain("rejected: 假识别文本已保留，未写入");
}, 30_000);

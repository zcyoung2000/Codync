// Real isolated Host and deterministic ACP; NOT a real model or an OS-clipboard test.
import { expect, open, test } from "nsh/test";

const code = `fn local_copy() -> &'static str { "NSH_LOCAL_CODE" }`;
const reply = "本地复制验收\n\n```rust\n" + code + "\n```\n\n只复制代码，不包含围栏或这段说明。";

test("native clipboard boundary and real Host group routing", async () => {
  const app = await open(".", { platform: "macos", width: 1200, height: 800, clipboard: "NSH_ISOLATED_SENTINEL" });
  await app.waitFor("label:选择 Bot:Native Clipboard QA", { timeout: 15000 });
  await app.press("label:选择 Bot:Native Clipboard QA");
  await app.waitFor("label:复制代码", { timeout: 15000 });
  await app.press("label:复制代码");
  await app.waitUntil(() => app.clipboard()?.trimEnd() === code, { timeout: 5000 });
  const menus: string[] = [];
  const walk = (node: any) => { if (node.label?.startsWith("消息操作:")) menus.push(node.label); for (const child of node.children ?? []) walk(child); };
  walk(app.accessibility());
  expect(menus.length).toBe(2);
  await app.press("label:" + menus[menus.length - 1]);
  await app.chooseMenuItem("复制消息");
  await app.keyboard.press("Escape");
  await app.waitUntil(() => app.clipboard() === reply, { timeout: 5000 });
  await app.screenshot(".nsh/visual/interactions-clipboard-fixture.png");
  await app.press("label:选择 Bot:Native Room QA");
  await app.waitFor("text:使用成员的 Agent 与模型");
  const send = async (text: string) => { await app.type("label:消息输入", text); await app.press("label:发送消息"); await app.waitUntil(() => app.value("label:消息输入") === "", { timeout: 10000 }); };
  const received = async (marker: string, count: number) => {
    await app.waitUntil(() => app.texts().filter(t => t.startsWith("ROOM_REPLY ") && t.includes(marker)).length === count, { timeout: 40000 });
    await app.waitUntil(() => !app.shows("label:停止 Bot"), { timeout: 15000 });
  };
  await send("NSH_ROOM_CASE_ALL");
  await received("NSH_ROOM_CASE_ALL", 2);
  expect(app.shows("label:发言成员:Alpha")).toBe(true);
  expect(app.shows("label:发言成员:Beta")).toBe(true);
  await app.type("label:消息输入", "@Be");
  expect(app.shows("label:提及成员:Beta")).toBe(true);
  expect(app.shows("label:提及成员:Alpha")).toBe(false);
  await app.screenshot(".nsh/visual/interactions-mention-fixture.png");
  await app.clear("label:消息输入");
  await app.type("label:消息输入", "@");
  await app.keyboard.press("Tab");
  await app.keyboard.press("ArrowDown");
  const selectedMentions: string[] = [];
  const findSelectedMentions = (node: any) => {
    if (node.label?.startsWith("提及成员:") && node.label.endsWith("，已选")) {
      selectedMentions.push(node.label);
    }
    for (const child of node.children ?? []) findSelectedMentions(child);
  };
  findSelectedMentions(app.accessibility());
  expect(selectedMentions.length).toBe(1);
  const selectedMember = selectedMentions[0].slice("提及成员:".length).replace("，已选", "");
  await app.press("label:" + selectedMentions[0]);
  await app.waitUntil(() => app.value("label:消息输入") === `@${selectedMember} `, { timeout: 5000 });
  await app.clear("label:消息输入");
  await app.type("label:消息输入", "@");
  await app.keyboard.press("Tab");
  await app.keyboard.press("Escape");
  expect(app.shows("label:群聊成员提及候选")).toBe(false);
  await app.clear("label:消息输入");
  await app.type("label:消息输入", "@Be");
  await app.keyboard.press("Tab");
  await app.keyboard.press("Enter");
  expect(app.value("label:消息输入")).toBe("@Beta ");
  await app.type("label:消息输入", "NSH_ROOM_CASE_BETA");
  await app.press("label:发送消息");
  await received("NSH_ROOM_CASE_BETA", 1);
  const containsBeta = (node: any): boolean => node.label === "发言成员:Beta" || (node.children ?? []).some(containsBeta);
  const betaRows: string[] = [];
  const findBeta = (node: any) => { if (node.label?.startsWith("消息行:") && containsBeta(node)) betaRows.push(node.label.slice("消息行:".length)); for (const child of node.children ?? []) findBeta(child); };
  findBeta(app.accessibility());
  const betaEntry = betaRows[betaRows.length - 1];
  expect(betaEntry).toBeTruthy();
  await app.press("label:消息操作:" + betaEntry);
  await app.chooseMenuItem("表情反应 > 👍");
  await app.keyboard.press("Escape");
  await app.waitUntil(() => app.texts().some(t => t.includes("👍")), { timeout: 10000 });
  await app.press("label:消息操作:" + betaEntry);
  await app.chooseMenuItem("回复");
  await app.keyboard.press("Escape");
  await send("NSH_ROOM_CASE_REPLY");
  await received("NSH_ROOM_CASE_REPLY", 1);
  await send("@everyone NSH_ROOM_CASE_EVERYONE");
  await received("NSH_ROOM_CASE_EVERYONE", 2);
  await app.screenshot(".nsh/visual/interactions-group-fixture.png");
}, 150000);

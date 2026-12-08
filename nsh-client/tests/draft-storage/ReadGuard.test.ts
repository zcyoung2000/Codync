import { expect, test } from "nsh/test";
import { persistDrafts, type DraftStorage } from "../../src/app/drafts";
import { ChatSession } from "../../src/features/chat/session";

const target = { botId: "bot-a", epoch: 1 };
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

function fixture(read: () => Promise<string | null>) {
  const session = new ChatSession();
  const writes: { key: string; value: string }[] = [];
  const notices: string[] = [];
  let acknowledgements = 0;
  const storage: DraftStorage = {
    getItem: read,
    async setItem(key, value) { writes.push({ key, value }); },
  };
  persistDrafts(session, message => notices.push(message), () => { acknowledgements++; }, storage);
  return { session, writes, notices, acknowledged: () => acknowledgements };
}

test("a rejected startup read never overwrites stored drafts or acknowledges a receipt", async () => {
  const { session, writes, notices, acknowledged } = fixture(async () => { throw new Error("storage read refused"); });
  session.edit(target, { text: "输入保留" });
  await flush();
  session.edit(target, { text: "继续编辑" });
  await flush();
  expect(writes).toEqual([]);
  expect(acknowledged()).toBe(0);
  expect(session.draft(target).text).toBe("继续编辑");
  expect(notices[0]).toContain("暂停写入");
});

test("malformed or over-budget saved data stays untouched instead of being replaced by an empty draft", async () => {
  for (const raw of ["", "{broken", JSON.stringify({ version: 2, lanes: [] }), "x".repeat(2 * 1024 * 1024 + 1)]) {
    const { session, writes, notices, acknowledged } = fixture(async () => raw);
    await flush();
    session.edit(target, { text: "本机新输入" });
    await flush();
    expect(writes).toEqual([]);
    expect(acknowledged()).toBe(0);
    expect(notices[0]).toContain("保留原内容");
  }
});

test("only a proven missing storage key allows first-launch draft writes", async () => {
  const { session, writes, notices, acknowledged } = fixture(async () => null);
  session.edit(target, { text: "首次启动草稿" });
  await flush();
  expect(writes.length).toBe(1);
  expect(writes[0].key).toBe("codync.chat-drafts.v1");
  const restored = new ChatSession();
  restored.restoreDrafts(JSON.parse(writes[0].value));
  expect(restored.draft(target).text).toBe("首次启动草稿");
  expect(acknowledged()).toBe(1);
  expect(notices).toEqual([]);
});

test("writes wait for the original read and include restored and newly edited lanes together", async () => {
  let resolve!: (value: string | null) => void;
  const pending = new Promise<string | null>(done => { resolve = done; });
  const { session, writes, acknowledged } = fixture(() => pending);
  const previous = new ChatSession();
  const other = { botId: "bot-b", epoch: 1 };
  previous.edit(other, { text: "原有 Bot 草稿" });
  session.edit(target, { text: "本次输入" });
  await flush();
  expect(writes).toEqual([]);
  expect(acknowledged()).toBe(0);
  resolve(JSON.stringify(previous.savedDrafts()));
  await flush();
  expect(writes.length).toBe(1);
  const restored = new ChatSession();
  restored.restoreDrafts(JSON.parse(writes[0].value));
  expect(restored.draft(target).text).toBe("本次输入");
  expect(restored.draft(other).text).toBe("原有 Bot 草稿");
  expect(acknowledged()).toBe(1);
});

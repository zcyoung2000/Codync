import { expect, test } from "nsh/test";
import { persistDrafts, type DraftStorage } from "../../src/app/drafts";
import { ChatSession, MAX_LANES, laneKey } from "../../src/features/chat/session";

const target = { botId: "saved-bot", epoch: 1 };
const current = { botId: "current-bot", epoch: 2 };
const row = () => ({ key: laneKey(target), text: "Saved input", files: [], reply: null });
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

test("a malformed later lane rejects the entire restore without changing earlier lanes or notifying subscribers", () => {
  for (const invalid of [
    { ...row(), key: "broken-json" },
    { ...row(), key: JSON.stringify(["bot", "", ""]) },
    { ...row(), key: JSON.stringify(["bot", "task", null]) },
    { ...row(), key: JSON.stringify(["bot", null, null]), text: 7 },
    { ...row(), key: JSON.stringify(["bot", null, null]), files: null },
    { ...row(), key: JSON.stringify(["bot", null, null]), reply: { id: "quote", text: "Missing author" } },
  ]) {
    const session = new ChatSession();
    session.edit(current, { text: "New input" });
    const before = session.savedDrafts();
    let notifications = 0;
    session.subscribe(() => notifications++);
    let refused = false;
    try { session.restoreDrafts({ version: 1, lanes: [row(), invalid] }); } catch { refused = true; }
    expect(refused).toBe(true);
    expect(session.savedDrafts()).toEqual(before);
    expect(session.draft(target).text).toBe("");
    expect(notifications).toBe(0);
  }
});

test("two differently encoded keys for the same target cannot silently overwrite one saved draft", () => {
  const session = new ChatSession();
  let refused = false;
  try {
    session.restoreDrafts({ version: 1, lanes: [row(), { ...row(), key: '[ "saved-bot", null, null ]', text: "Conflicting input" }] });
  } catch { refused = true; }
  expect(refused).toBe(true);
  expect(session.savedDrafts()).toEqual({ version: 1, lanes: [] });
});

test("capacity is checked before merging any saved lane over the current input", () => {
  const session = new ChatSession();
  for (let index = 0; index < MAX_LANES - 1; index++) session.edit({ botId: `current-${index}`, epoch: 1 }, { text: `Input ${index}` });
  const before = session.savedDrafts();
  let refused = false;
  try {
    session.restoreDrafts({ version: 1, lanes: [row(), { ...row(), key: JSON.stringify(["second-saved-bot", null, null]) }] });
  } catch { refused = true; }
  expect(refused).toBe(true);
  expect(session.savedDrafts()).toEqual(before);
  expect(session.draft(target).text).toBe("");
});

test("a valid complete restore preserves newer edits and restores quotes while dropping expired upload stages", () => {
  const session = new ChatSession();
  session.edit(current, { text: "Newer input" });
  const reply = { id: "source-entry", author: "author-bot", text: "Quoted text", artifact: "artifact-id", part: true };
  session.restoreDrafts({ version: 1, lanes: [
    { ...row(), files: [{ id: "expired-upload", name: "old.txt", size: 3, type: "text/plain" }], reply },
    { ...row(), key: laneKey(current), text: "Stale saved input" },
  ] });
  expect(session.draft(target).text).toBe("Saved input");
  expect(session.draft(target).reply).toEqual(reply);
  expect(session.draft(target).files).toEqual([]);
  expect(session.notice(target)).toContain("1 个附件暂存不会跨应用会话恢复");
  expect(session.draft(current).text).toBe("Newer input");
});

test("empty unused lanes may make room without preventing a valid saved draft from restoring", () => {
  const session = new ChatSession();
  for (let index = 0; index < MAX_LANES; index++) session.edit({ botId: `empty-${index}`, epoch: 1 }, { text: "" });
  session.restoreDrafts({ version: 1, lanes: [row()] });
  expect(session.draft(target).text).toBe("Saved input");
});

test("an invalid saved lane prevents persistence and ACK instead of writing a partially restored set", async () => {
  const session = new ChatSession();
  const original = JSON.stringify({ version: 1, lanes: [row(), { ...row(), key: "invalid" }] });
  const writes: string[] = [];
  const notices: string[] = [];
  let acknowledgements = 0;
  const storage: DraftStorage = {
    async getItem() { return original; },
    async setItem(_key, value) { writes.push(value); },
  };
  persistDrafts(session, message => notices.push(message), () => acknowledgements++, storage);
  session.edit(current, { text: "Current window input" });
  await flush();
  session.edit(current, { text: "Keep editing safely" });
  await flush();
  expect(session.draft(current).text).toBe("Keep editing safely");
  expect(session.draft(target).text).toBe("");
  expect(writes).toEqual([]);
  expect(acknowledgements).toBe(0);
  expect(notices[0]).toContain("保留原内容");
});

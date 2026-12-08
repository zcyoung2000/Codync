import { expect, test } from "nsh/test";
import { installLibraryComposer, type LibraryDraftStorage } from "../../src/app/library";
import type { FeatureClient } from "../../src/features/contracts";
import { attach, sendPort } from "../../src/features/library/ports";
import { deferred, harness } from "../chat/harness";

const first = "bot-a/artifact/aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const second = "bot-b/artifact/bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const third = "bot-a/artifact/cccccccc-cccc-4ccc-8ccc-cccccccccccc";
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

function fixture(storage: LibraryDraftStorage) {
  const notices: string[] = [];
  const acknowledgements: string[] = [];
  const { port: conversation } = harness();
  conversation.acknowledgeSavedDrafts = source => acknowledgements.push(source);
  const client: FeatureClient = {
    online: () => true, botId: () => "bot-a", botConfig: () => ({}), notify: message => notices.push(message),
    read: async () => { throw new Error("No Host read permitted"); },
    mutate: async () => { throw new Error("No Host mutation permitted"); },
  };
  const close = installLibraryComposer(client, conversation, storage);
  return { client, port: sendPort(client)!, close, notices, acknowledgements };
}

test("startup waits, merges only edited artifact lanes and notifies mounted composer observers", async () => {
  const reading = deferred<string | null>();
  const writes: { key: string; value: string }[] = [];
  const state = fixture({ getItem: () => reading.promise, async setItem(key, value) { writes.push({ key, value }); } });
  const observations: string[] = [];
  const detach = attach(state.client, { events() {}, invalid() {}, open() {}, change() { observations.push(state.port.draft(second)); } });
  try {
    state.port.setDraft(first, "本次编辑");
    state.port.setDraft(third, "");
    state.port.recorded?.("original-receipt");
    await flush();
    expect(writes).toEqual([]);
    expect(state.acknowledgements).toEqual([]);
    reading.resolve(JSON.stringify([[first, "旧内容"], [second, "另一个 Bot 的草稿"], [third, "用户已清除的内容"]]));
    await flush();
    expect(state.port.draft(first)).toBe("本次编辑");
    expect(state.port.draft(second)).toBe("另一个 Bot 的草稿");
    expect(state.port.draft(third)).toBe("");
    expect(observations).toEqual(["另一个 Bot 的草稿"]);
    expect(writes).toEqual([{ key: "codync.library-drafts.v1", value: JSON.stringify([[first, "本次编辑"], [second, "另一个 Bot 的草稿"], [third, ""]]) }]);
    expect(state.acknowledgements).toEqual(["library"]);
  } finally { detach(); state.close(); }
});

test("a failed read preserves original storage and keeps further edits window-local without ACK", async () => {
  const reading = deferred<string | null>();
  const writes: string[] = [];
  const state = fixture({ getItem: () => reading.promise, async setItem(_key, value) { writes.push(value); } });
  try {
    state.port.setDraft(first, "读取前输入");
    reading.reject(new Error("Read refused"));
    await flush();
    state.port.setDraft(first, "继续输入");
    state.port.recorded?.("terminal-receipt");
    await flush();
    expect(state.port.draft(first)).toBe("继续输入");
    expect(writes).toEqual([]);
    expect(state.acknowledgements).toEqual([]);
    expect(state.notices[0]).toContain("暂停写入以保留原记录");
  } finally { state.close(); }
});

test("every stored row validates before import, including duplicate identities and UTF-8 read budgets", async () => {
  const invalid = [
    "", "{broken", "null", "{}", JSON.stringify([[first, "原草稿"], [second, 42]]),
    JSON.stringify([[first, "原草稿"], [first, "重复草稿"]]), JSON.stringify([[first, "原草稿", "extra"]]),
    JSON.stringify([[first, "原草稿"], [second, "x".repeat(32 * 1024 + 1)]]),
    JSON.stringify([[first, "原草稿"], ["x".repeat(1025), "过长身份"]]),
    JSON.stringify(Array.from({ length: 129 }, (_, index) => [`stored-${index}`, "原草稿"])),
    JSON.stringify(Array.from({ length: 32 }, (_, index) => [`stored-${index}`, "中".repeat(32 * 1024)])),
  ];
  for (const original of invalid) {
    const writes: string[] = [];
    const state = fixture({ async getItem() { return original; }, async setItem(_key, value) { writes.push(value); } });
    try {
      await flush();
      expect(state.port.draft(first)).toBe("");
      state.port.setDraft(third, "新草稿");
      state.port.recorded?.("terminal-receipt");
      await flush();
      expect(writes).toEqual([]);
      expect(state.acknowledgements).toEqual([]);
      expect(state.port.draft(third)).toBe("新草稿");
      expect(state.notices[0]).toContain("无法完整读取");
    } finally { state.close(); }
  }
});

test("combined stored and early draft capacity is checked atomically before any original lane imports", async () => {
  for (const rows of [
    Array.from({ length: 128 }, (_, index) => [`stored-${index}`, "原草稿"]),
    Array.from({ length: 31 }, (_, index) => [`stored-${index}`, "x".repeat(32 * 1024)]),
  ]) {
    const reading = deferred<string | null>();
    const writes: string[] = [];
    const state = fixture({ getItem: () => reading.promise, async setItem(_key, value) { writes.push(value); } });
    try {
      const text = rows.length === 128 ? "本次输入" : "中".repeat(32 * 1024);
      state.port.setDraft(first, text);
      if (rows.length !== 128) {
        for (let index = 0; index < 11; index++) state.port.setDraft(`new-${index}`, "中".repeat(32 * 1024));
      }
      reading.resolve(JSON.stringify(rows));
      await flush();
      expect(state.port.draft(first)).toBe(text);
      expect(state.port.draft("stored-0")).toBe("");
      expect(writes).toEqual([]);
      expect(state.acknowledgements).toEqual([]);
      expect(state.notices[0]).toContain("保留原记录");
    } finally { state.close(); }
  }
});

test("clean restore does not rewrite storage and only a missing key permits a first-launch save", async () => {
  for (const original of [null, JSON.stringify([[second, "原草稿"]])]) {
    const writes: string[] = [];
    const state = fixture({ async getItem() { return original; }, async setItem(_key, value) { writes.push(value); } });
    try {
      await flush();
      expect(writes).toEqual([]);
      expect(state.acknowledgements).toEqual([]);
      expect(state.port.draft(second)).toBe(original === null ? "" : "原草稿");
      state.port.setDraft(first, "新草稿");
      await flush();
      expect(writes.length).toBe(1);
      expect(JSON.parse(writes[0])).toEqual(original === null ? [[first, "新草稿"]] : [[second, "原草稿"], [first, "新草稿"]]);
      expect(state.acknowledgements).toEqual(["library"]);
    } finally { state.close(); }
  }
});

test("an older identical-content write cannot acknowledge a newer recorded receipt", async () => {
  const writes: string[] = [];
  const completions: ReturnType<typeof deferred<void>>[] = [];
  const state = fixture({
    async getItem() { return JSON.stringify([[first, "相同内容"]]); },
    async setItem(_key, value) { writes.push(value); const completion = deferred<void>(); completions.push(completion); await completion.promise; },
  });
  try {
    await flush();
    state.port.recorded?.("first-receipt");
    state.port.setDraft(first, "相同内容");
    state.port.recorded?.("second-receipt");
    completions[0].resolve();
    await flush();
    expect(writes.length).toBe(2);
    expect(writes[0]).toBe(writes[1]);
    expect(state.acknowledgements).toEqual([]);
    completions[1].resolve();
    await flush();
    expect(state.acknowledgements).toEqual(["library"]);
  } finally { state.close(); }
});

test("a failed in-flight write retains newer input and pauses without replaying or acknowledging", async () => {
  const firstWrite = deferred<void>();
  const writes: string[] = [];
  const state = fixture({
    async getItem() { return JSON.stringify([[second, "原草稿"]]); },
    async setItem(_key, value) { writes.push(value); if (writes.length === 1) await firstWrite.promise; },
  });
  try {
    await flush();
    state.port.setDraft(first, "旧输入");
    state.port.setDraft(first, "较新输入");
    state.port.recorded?.("terminal-receipt");
    firstWrite.reject(new Error("Write result lost"));
    await flush();
    expect(state.port.draft(first)).toBe("较新输入");
    expect(state.port.draft(second)).toBe("原草稿");
    expect(writes.length).toBe(1);
    expect(state.acknowledgements).toEqual([]);
    expect(state.notices[0]).toContain("保存结果未确认");
    await flush();
    expect(writes.length).toBe(1);
    state.port.setDraft(first, "用户继续编辑");
    await flush();
    expect(writes.length).toBe(2);
    expect(JSON.parse(writes[1])).toEqual([[second, "原草稿"], [first, "用户继续编辑"]]);
    expect(state.acknowledgements).toEqual(["library"]);
  } finally { state.close(); }
});

test("closing while reading or writing prevents late writes, receipt ACK and composer rebinding", async () => {
  for (const phase of ["read", "write"]) {
    const reading = deferred<string | null>();
    const writing = deferred<void>();
    const writes: string[] = [];
    const state = fixture({ getItem: () => reading.promise, async setItem(_key, value) { writes.push(value); await writing.promise; } });
    state.port.setDraft(first, "本次输入");
    if (phase === "write") { reading.resolve(null); await flush(); }
    state.close();
    reading.resolve(JSON.stringify([[second, "旧草稿"]]));
    writing.resolve();
    await flush();
    expect(writes.length).toBe(phase === "read" ? 0 : 1);
    expect(state.acknowledgements).toEqual([]);
    expect(sendPort(state.client)).toBe(null);
    expect(state.port.draft(second)).toBe("");
  }
});

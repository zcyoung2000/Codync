import { expect, test } from "nsh/test";
import { createPreferences, type PreferencesStorage } from "../../src/app/preferences";

const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));
const saved = { appearance: "light", language: "en", textSize: "large", groupBots: false, notifyReplies: false, activityWindow: true };
const restoredSaved = { ...saved, foldedThreadSections: [], threadFilter: "all", threadGrouping: "bot", threadOrder: "status", threadActive: false };

test("changes before restoration wait for the original settings and preserve every untouched field", async () => {
  let resolve!: (value: string | null) => void;
  const reading = new Promise<string | null>(done => { resolve = done; });
  const writes: string[] = [];
  const appearances: string[] = [];
  const preferences = createPreferences({ getItem: () => reading, async setItem(_key, value) { writes.push(value); } }, value => appearances.push(value));
  try {
    preferences.update({ appearance: "dark" });
    preferences.update({ notifyReplies: true });
    await flush();
    expect(writes).toEqual([]);
    expect(preferences.error()).toContain("仍在读取");
    resolve(JSON.stringify(saved));
    await flush();
    const expected = { ...restoredSaved, appearance: "dark", notifyReplies: true };
    expect(preferences.value()).toEqual(expected);
    expect(writes.map(value => JSON.parse(value))).toEqual([expected]);
    expect(appearances).toEqual(["dark", "dark", "dark"]);
    expect(preferences.error()).toBe("");
  } finally { preferences.close(); }
});

test("read failure blocks writes even when the user keeps changing this window's settings", async () => {
  const writes: string[] = [];
  const preferences = createPreferences({ async getItem() { throw new Error("Read refused"); }, async setItem(_key, value) { writes.push(value); } }, () => {});
  try {
    preferences.update({ appearance: "dark" });
    await flush();
    preferences.update({ groupBots: false });
    await flush();
    expect(writes).toEqual([]);
    expect(preferences.value().appearance).toBe("dark");
    expect(preferences.value().groupBots).toBe(false);
    expect(preferences.error()).toContain("暂停保存以保留原记录");
  } finally { preferences.close(); }
});

test("invalid saved data never becomes permission to overwrite the stored preferences with defaults", async () => {
  for (const original of ["", "{broken", "null", "[]", '{"appearance":"invalid"}', '{"notifyReplies":"true"}']) {
    const writes: string[] = [];
    const preferences = createPreferences({ async getItem() { return original; }, async setItem(_key, value) { writes.push(value); } }, () => {});
    try {
      await flush();
      preferences.update({ activityWindow: true });
      await flush();
      expect(writes).toEqual([]);
      expect(preferences.error()).toContain("保留原记录");
    } finally { preferences.close(); }
  }
});

test("a failed write stays unconfirmed with no automatic replay until a new explicit preference change", async () => {
  const writes: string[] = [];
  let fail = true;
  const storage: PreferencesStorage = {
    async getItem() { return JSON.stringify(saved); },
    async setItem(_key, value) { writes.push(value); if (fail) throw new Error("Write result lost"); },
  };
  const preferences = createPreferences(storage, () => {});
  try {
    await flush();
    preferences.update({ appearance: "dark" });
    expect(preferences.error()).toContain("结果尚未确认");
    await flush();
    expect(preferences.error()).toContain("保存结果未确认");
    expect(writes.length).toBe(1);
    fail = false;
    await flush();
    expect(writes.length).toBe(1);
    expect(preferences.error()).toContain("保存结果未确认");
    preferences.update({ notifyReplies: true });
    await flush();
    expect(writes.map(value => JSON.parse(value))).toEqual([{ ...restoredSaved, appearance: "dark" }, { ...restoredSaved, appearance: "dark", notifyReplies: true }]);
    expect(preferences.error()).toBe("");
  } finally { preferences.close(); }
});

test("an earlier successful write cannot clear a newer unconfirmed preference change", async () => {
  const writes: string[] = [];
  const completions: (() => void)[] = [];
  const preferences = createPreferences({
    async getItem() { return JSON.stringify(saved); },
    async setItem(_key, value) { writes.push(value); await new Promise<void>(resolve => completions.push(resolve)); },
  }, () => {});
  try {
    await flush();
    preferences.update({ appearance: "dark" });
    await flush();
    preferences.update({ notifyReplies: true });
    completions[0]();
    await flush();
    expect(writes.length).toBe(2);
    expect(preferences.error()).toContain("结果尚未确认");
    completions[1]();
    await flush();
    expect(preferences.error()).toBe("");
  } finally { preferences.close(); }
});

test("a missing key permits the first save and legacy partial preferences still restore without an unsolicited write", async () => {
  for (const original of [null, JSON.stringify({ appearance: "dark" })]) {
    const writes: string[] = [];
    const preferences = createPreferences({ async getItem() { return original; }, async setItem(_key, value) { writes.push(value); } }, () => {});
    try {
      await flush();
      expect(writes).toEqual([]);
      expect(preferences.value().appearance).toBe(original === null ? "system" : "dark");
      preferences.update({ groupBots: false });
      await flush();
      expect(writes.length).toBe(1);
      expect(JSON.parse(writes[0]).groupBots).toBe(false);
    } finally { preferences.close(); }
  }
});

test("thread sorting keeps legacy choices and activity is an independent preference", async () => {
  for (const threadOrder of ["status", "created"] as const) {
    const writes: string[] = [];
    const foldedThreadSections = [`folder:/${"segment/".repeat(80)}`];
    const preferences = createPreferences({ async getItem() { return JSON.stringify({ threadOrder, threadGrouping: "none", foldedThreadSections }); }, async setItem(_key, value) { writes.push(value); } }, () => {});
    try {
      await flush();
      expect(preferences.value().threadOrder).toBe(threadOrder);
      expect(preferences.value().threadActive).toBe(false);
      expect(preferences.value().foldedThreadSections).toEqual(foldedThreadSections);
      expect(writes).toEqual([]);
      preferences.update({ threadActive: true, threadGrouping: "folder" });
      await flush();
      expect(JSON.parse(writes[0]).threadOrder).toBe(threadOrder);
      expect(JSON.parse(writes[0]).threadActive).toBe(true);
      expect(JSON.parse(writes[0]).threadGrouping).toBe("folder");
    } finally { preferences.close(); }
  }
});

test("early activity edits preserve restored grouping and status; invalid activity blocks saving", async () => {
  for (const threadActive of [true, "invalid"] as const) {
    let resolve!: (value: string | null) => void;
    const reading = new Promise<string | null>(done => { resolve = done; });
    const writes: string[] = [];
    const preferences = createPreferences({ getItem: () => reading, async setItem(_key, value) { writes.push(value); } }, () => {});
    try {
      preferences.update({ threadActive: false });
      expect(writes).toEqual([]);
      resolve(JSON.stringify({ threadActive, threadGrouping: "computer", threadOrder: "created" }));
      await flush();
      if (threadActive === true) {
        expect(preferences.value().threadActive).toBe(false);
        expect(preferences.value().threadGrouping).toBe("computer");
        expect(preferences.value().threadOrder).toBe("created");
        expect(writes.length).toBe(1);
      } else {
        expect(writes).toEqual([]);
        expect(preferences.error()).toContain("暂停保存");
      }
    } finally { preferences.close(); }
  }
});

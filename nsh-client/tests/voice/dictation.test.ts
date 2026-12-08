import { expect, test } from "nsh/test";
import { DictationController, type DraftIdentity, type Recognition } from "../../src/features/voice/dictation";

class Recognizer {
  listeners: Record<string, ((value?: unknown) => void)[]> = {};
  aborted = 0;
  on(event: string, listener: (value?: unknown) => void) { this.listeners[event] = [...(this.listeners[event] ?? []), listener]; return () => { this.listeners[event] = this.listeners[event].filter(current => current !== listener); }; }
  emit(event: string, value?: unknown) { for (const listener of [...(this.listeners[event] ?? [])]) listener(value); }
  stop() { this.emit("end", { text: "finished" }); }
  abort() { this.aborted++; }
}

function fixture() {
  let draft: DraftIdentity = { key: "bot-a/epoch-1", revision: 1, text: "Draft", enabled: true };
  const recognizer = new Recognizer();
  const controller = new DictationController({ available: async () => true, start: () => recognizer as unknown as Recognition }, {
    read: () => draft,
    replace: (expected, text) => {
      if (draft.key !== expected.key || draft.revision !== expected.revision || draft.text !== expected.text || !draft.enabled) return null;
      draft = { ...draft, text, revision: draft.revision + 1 }; return draft;
    },
  });
  return { controller, recognizer, draft: () => draft, edit: (change: Partial<DraftIdentity>) => { draft = { ...draft, ...change, revision: draft.revision + 1 }; } };
}

test("whole speech transcripts replace their own prior partial text", async () => {
  const item = fixture(); await item.controller.initialize(); item.controller.start();
  item.recognizer.emit("start"); item.recognizer.emit("result", { text: "hello", isFinal: false });
  item.recognizer.emit("result", { text: "hello world", isFinal: true });
  expect(item.draft().text).toBe("Draft hello world");
  item.recognizer.emit("end", { text: "hello world" });
  expect(item.controller.notice).toBe("听写已结束，草稿尚未发送。");
}, 30_000);

test("manual editing ends dictation and survives late speech results", async () => {
  const item = fixture(); await item.controller.initialize(); item.controller.start();
  const delayed = [...item.recognizer.listeners.result];
  item.edit({ text: "manual edit" }); item.controller.synchronize();
  delayed.forEach(listener => listener({ text: "late", isFinal: true }));
  expect(item.draft().text).toBe("manual edit"); expect(item.recognizer.aborted).toBe(1);
}, 30_000);

test("target changes and readonly transitions refuse transcription writes", async () => {
  const item = fixture(); await item.controller.initialize(); item.controller.start();
  item.edit({ key: "bot-b/epoch-2", text: "another draft", enabled: false });
  item.recognizer.emit("result", { text: "stale", isFinal: true });
  expect(item.draft().text).toBe("another draft"); expect(item.controller.active).toBe(false);
}, 30_000);

import { expect, test } from "nsh/test";
import { ConversationFind, findRanges, MAX_FIND_MATCHES, searchableBlocks } from "../../src/features/chat/find";
import { entryKey, entryTarget } from "../../src/features/chat/session";
import { message, permission } from "./harness";

test("find preserves original UTF-16 positions through case folding and never counts overlaps twice", () => {
  expect(findRanges("İΣς😀", "i\u0307")).toEqual([{ start: 0, end: 1 }]);
  expect(findRanges("İΣς😀", "σ")).toEqual([{ start: 1, end: 2 }, { start: 2, end: 3 }]);
  expect(findRanges("İΣς😀", "😀")).toEqual([{ start: 3, end: 5 }]);
  expect(findRanges("aaaa", "aa")).toEqual([{ start: 0, end: 2 }, { start: 2, end: 4 }]);
  expect(findRanges("text", " ")).toEqual([]);
});

test("search uses the official parsed Markdown's displayed blocks rather than syntax or destinations", () => {
  const entry = { ...message(), text: "A **bold** word and [label](https://secret.invalid).\n\n```ts\nconst visible = 1;\n```" };
  expect(searchableBlocks(entry)).toEqual(["A bold word and label.", "const visible = 1;"]);
  const find = new ConversationFind();
  find.update([entry], "bold word");
  expect(find.matches.length).toBe(1);
  find.update([entry], "secret.invalid");
  expect(find.matches.length).toBe(0);
  expect(searchableBlocks({ ...entry, kind: "user" })).toEqual([entry.text]);
  expect(searchableBlocks(permission())).toEqual([]);
  expect(searchableBlocks({ ...entry, data: { removed: true } })).toEqual([]);
});

test("find wraps both ways and keeps the same message match after older rows or streamed text arrive", () => {
  const first = { ...message("first"), text: "needle one" };
  const second = { ...message("second"), text: "needle two" };
  const older = { ...message("older"), seq: 0, text: "needle old" };
  const find = new ConversationFind();
  find.update([first, second], "needle");
  expect(find.step(false)?.entry).toBe(entryKey(entryTarget(second)));
  expect(find.step(true)?.entry).toBe(entryKey(entryTarget(first)));
  find.step(true);
  find.update([older, first, { ...second, text: "needle two streamed" }], "needle");
  expect(find.current()?.entry).toBe(entryKey(entryTarget(second)));
  expect(find.active).toBe(2);
  find.update([older, first], "needle");
  expect(find.current()?.entry).toBe(entryKey(entryTarget(older)));
  find.update([first, second], "two");
  expect(find.active).toBe(0);
  expect(find.current()?.entry).toBe(entryKey(entryTarget(second)));
});

test("find budgets are explicit and blocks and messages cannot form a cross-boundary match", () => {
  const find = new ConversationFind();
  find.update([{ ...message(), text: "a ".repeat(MAX_FIND_MATCHES + 1) }], "a");
  expect(find.matches.length).toBe(MAX_FIND_MATCHES);
  expect(find.truncated).toBe(true);
  find.update([{ ...message(), text: "a ".repeat(MAX_FIND_MATCHES) }], "a");
  expect(find.matches.length).toBe(MAX_FIND_MATCHES);
  expect(find.truncated).toBe(false);
  find.update([{ ...message(), text: "one\n\ntwo" }, { ...message("other"), text: "three" }], "one\ntwo");
  expect(find.matches.length).toBe(0);
  find.update([{ ...message(), text: "x".repeat(2 * 1024 * 1024 + 1) }], "x");
  expect(find.truncated).toBe(true);
  expect(find.matches.length).toBe(0);
});

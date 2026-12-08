import { expect, test } from "nsh/test";
import { parseArchive } from "../../src/app/archive";

const row = { botId: "bot-a", id: "task-a", thread: "thread-a", title: "Old work", endedAt: 100 };

test("archived threads retain their real owner and enforce the chronological cursor", () => {
  expect(parseArchive({ threads: [row], more: true }, 101)).toEqual({ rows: [row], more: true });
  expect(() => parseArchive({ threads: [row], more: true }, 100)).toThrow();
  expect(() => parseArchive({ threads: [{ ...row, botId: "" }], more: true })).toThrow();
  expect(() => parseArchive({ threads: [row, row], more: true })).toThrow();
  expect(() => parseArchive({ threads: [row], more: "yes" })).toThrow();
  expect(() => parseArchive({ threads: [{ ...row, endedAt: null }], more: false })).toThrow();
});

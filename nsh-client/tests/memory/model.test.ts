import { expect, test } from "nsh/test";
import type { JsonObject } from "../../src/features/contracts";
import { parseFile, parseMemory, type FileTarget } from "../../src/features/memory/model";
import { file, memory, noteHash } from "./fixtures";

const target: FileTarget = { botId: "alpha", shared: false, name: "topic.md", version: 10, hash: noteHash, memoryRev: 5 };

test("parses official numeric fact and dream identities, quotas, sources and notes", () => {
  const view = parseMemory(memory(), "alpha");
  expect(view.bot.entries[0].id).toBe("22");
  expect(view.bot.entries[0].evidence).toEqual(["message-bot"]);
  expect(view.dreams[0].added[0].id).toBe("31");
  expect(view.files?.folderCap).toBe(20);
  expect(view.project?.path).toBe("/fixture/project/MEMORY.md");
});

test("rejects another bot in either facts or Dreams and malformed quotas", () => {
  expect(() => parseMemory(memory("beta"), "alpha")).toThrow();
  const source = memory();
  source.memoryRev = Number.MAX_SAFE_INTEGER + 1;
  expect(() => parseMemory(source, "alpha")).toThrow();
});

test("accepts older Hosts without notes or project body and honest empty layers", () => {
  const source = memory();
  delete source.files;
  source.projectMemory = null;
  source.dreams = [];
  const view = parseMemory(source, "alpha");
  expect(view.files).toBe(null);
  expect(view.project).toBe(null);
  expect(view.dreams).toEqual([]);
});

test("binds detail and versions to bot, layer, filename, listed hash and listed version", () => {
  expect(parseFile(file(), target).versions[1].content).toBe(null);
  expect(() => parseFile(file("beta"), target)).toThrow();
  expect(() => parseFile(file("alpha", true), target)).toThrow();
  expect(() => parseFile(file(), { ...target, hash: "different" })).toThrow();
  expect(() => parseFile(file(), { ...target, name: "other.md" })).toThrow();
  expect(() => parseFile(file(), { ...target, version: 99 })).toThrow();
});

test("accepts shared versions and rejects more than twenty versions", () => {
  expect(parseFile(file("alpha", true), { ...target, shared: true }).versions.length).toBe(2);
  const source = file();
  const version = (source.versions as JsonObject[])[0];
  source.versions = Array.from({ length: 21 }, (_, index) => ({ ...version, id: index + 1 }));
  expect(() => parseFile(source, target)).toThrow();
});

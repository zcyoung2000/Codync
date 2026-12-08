import { expect, test } from "nsh/test";
import { grantedPath, readGrantedFiles, type GrantedFileReader } from "../../src/features/chat/uploads";
import { deferred } from "./harness";

test("system URI reader handles the granted exact path without sibling discovery", async () => {
  const calls: string[] = [];
  const reader: GrantedFileReader = {
    stat: async path => { calls.push(`stat:${path}`); return { size: 3, isFile: () => true }; },
    readFile: async path => { calls.push(`read:${path}`); return new Uint8Array([1, 2, 3]); },
  };
  const files = await readGrantedFiles(["file:///temporary/%E4%B8%AD%E6%96%87.txt"], reader, () => true);
  expect(files.map(file => ({ name: file.name, size: file.size }))).toEqual([{ name: "中文.txt", size: 3 }]);
  expect(calls).toEqual(["stat:/temporary/中文.txt", "read:/temporary/中文.txt"]);
});

test("remote and nonfile URI inputs are rejected before any read", () => {
  expect(() => grantedPath("https://example.invalid/file")).toThrow();
  expect(() => grantedPath("file://remote-machine/file")).toThrow();
});

test("large or nonregular files never reach byte reading", async () => {
  let reads = 0;
  const reader: GrantedFileReader = {
    stat: async () => ({ size: 21 * 1024 * 1024, isFile: () => true }),
    readFile: async () => { reads += 1; return new Uint8Array(); },
  };
  await expect(readGrantedFiles(["file:///large.bin"], reader, () => true)).rejects.toThrow();
  expect(reads).toBe(0);
});

test("target change while reading metadata prevents byte reads and attachments", async () => {
  const metadata = deferred<{ size: number; isFile(): boolean }>();
  let valid = true;
  let reads = 0;
  const reader: GrantedFileReader = { stat: () => metadata.promise, readFile: async () => { reads += 1; return new Uint8Array([1]); } };
  const reading = readGrantedFiles(["file:///original.txt"], reader, () => valid);
  valid = false;
  metadata.resolve({ size: 1, isFile: () => true });
  await expect(reading).rejects.toThrow();
  expect(reads).toBe(0);
});

test("file size changes and excess count are refused without partial staging", async () => {
  const reader: GrantedFileReader = { stat: async () => ({ size: 1, isFile: () => true }), readFile: async () => new Uint8Array([1, 2]) };
  await expect(readGrantedFiles(["file:///changed.txt"], reader, () => true)).rejects.toThrow();
  await expect(readGrantedFiles(["file:///one.txt", "file:///two.txt"], reader, () => true, 1)).rejects.toThrow();
});

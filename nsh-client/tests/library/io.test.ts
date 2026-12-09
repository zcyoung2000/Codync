import { Buffer } from "buffer";
import { createHash } from "crypto";
import { expect, test } from "nsh/test";
import type { Json } from "../../src/features/contracts";
import { chunk, dimensions, readDocument, readFileBytes, readPicture } from "../../src/features/library/io";
import { CHUNK, json, record } from "../../src/features/library/model";
import { receiveLibraryReadState } from "../../src/features/library/read-state";
import { FakeClient, HTML, PNG, artifact, attachment, deferred, fileReply, fileRow, uploadReply } from "./fixtures";

test("requires exact canonical base64, declared size and bounded offset", () => {
  expect(Array.from(chunk({ size: 1, data: "AA==" }, 1, 0))).toEqual([0]);
  expect(() => chunk({ size: 1, data: "AB==" }, 1, 0)).toThrow();
  expect(() => chunk({ size: 2, data: "AA==" }, 1, 0)).toThrow();
  expect(() => chunk({ size: 1, data: "AA==" }, 1, 1)).toThrow();
  expect(() => chunk({ size: 1, data: "AAAA" }, 1, 0)).toThrow();
});

test("reads whole artifact HTML through the bridge target and verifies SHA-256", async () => {
  const client = new FakeClient();
  const document = await readDocument(client, client.current, () => true);
  expect(document.html).toBe(HTML);
  expect(client.reads).toEqual([{ method: "readArtifact", body: { botId: client.current.botId, artifact: client.current } }]);
  client.current = { ...client.current, sha256: "0".repeat(64) };
  await expect(readDocument(client, client.current, () => true)).rejects.toThrow();
});

test("discards a late artifact reply after the captured panel request changed", async () => {
  const client = new FakeClient(); const pending = deferred<Json>(); let current = true;
  client.readReply = () => pending.promise;
  const read = readDocument(client, client.current, () => current);
  current = false; pending.resolve(client.document());
  await expect(read).rejects.toThrow();
  expect(client.reads.length).toBe(1);
});

test("rejects changed artifact metadata and never falls back to official chunk shape", async () => {
  const client = new FakeClient(); const expected = client.current;
  client.html = HTML + " ".repeat(CHUNK); client.current = artifact(client.html, { rev: 2 });
  await expect(readDocument(client, expected, () => true)).rejects.toThrow();
  expect(client.reads.length).toBe(1);
  client.reads = []; client.readReply = () => json({ artifact: expected, size: expected.size, data: Buffer.from(HTML).toString("base64") });
  await expect(readDocument(client, expected, () => true)).rejects.toThrow();
  expect(client.reads.length).toBe(1);
});

test("fails closed without declared content capabilities or in thread-only context", async () => {
  const client = new FakeClient();
  receiveLibraryReadState(client, null);
  await expect(readDocument(client, client.current, () => true)).rejects.toThrow();
  await expect(readFileBytes(client, attachment(), () => true)).rejects.toThrow();
  expect(client.reads.length).toBe(0);
  client.projectReads(false);
  await expect(readDocument(client, client.current, () => true)).rejects.toThrow();
  await expect(readFileBytes(client, attachment(), () => true)).rejects.toThrow();
  expect(client.reads.length).toBe(0);
});

test("rejects mismatched generation and capability withdrawal during a whole read", async () => {
  const client = new FakeClient();
  client.readReply = () => json({ ...record(client.document()), target: { botId: client.current.botId, generation: "older", artifact: client.current } });
  await expect(readDocument(client, client.current, () => true)).rejects.toThrow();
  const pending = deferred<Json>(); client.readReply = () => pending.promise;
  const read = readDocument(client, client.current, () => true);
  receiveLibraryReadState(client, null); pending.resolve(client.document());
  await expect(read).rejects.toThrow();
  expect(client.reads.length).toBe(2);
});

test("readUpload uses the whole bridge contract with exact entry/upload/name/size", async () => {
  const client = new FakeClient(); const bytes = Buffer.alloc(CHUNK + 7, 1); const target = attachment(bytes);
  client.readReply = () => uploadReply(target, bytes);
  expect((await readFileBytes(client, target, () => true)).length).toBe(bytes.length);
  expect(client.reads).toEqual([{ method: "readUpload", body: { botId: target.botId, entryId: target.entryId, uploadId: target.id, name: target.name, size: target.size } }]);
  client.readReply = () => uploadReply({ ...target, entryId: "different_entry" }, bytes);
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
});

test("a same-Bot generation change rejects an in-flight upload", async () => {
  const client = new FakeClient(); const target = attachment(); const pending = deferred<Json>();
  client.readReply = () => pending.promise;
  const read = readFileBytes(client, target, () => true);
  client.generation = "1"; client.projectReads(); pending.resolve(uploadReply(target));
  await expect(read).rejects.toThrow();
  expect(client.reads.length).toBe(1);
});

test("upload contract rejects false hash claims and noncanonical whole-file data", async () => {
  const client = new FakeClient(); const target = attachment();
  client.readReply = () => json({ ...record(uploadReply(target)), integrity: "sha256" });
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
  client.readReply = () => json({ ...record(uploadReply(target)), data: "AA==" });
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
});

test("Bot files keep chunk mode, exact entry/file metadata and whole SHA-256", async () => {
  const client = new FakeClient(); const bytes = Buffer.alloc(CHUNK + 7, 1);
  const target = { ...attachment(bytes), kind: "file" as const, id: "dddddddd-dddd-4ddd-8ddd-dddddddddddd", key: "file:loaded_entry:dddddddd-dddd-4ddd-8ddd-dddddddddddd", entryId: "loaded_entry", name: "notes.txt", sha256: createHash("sha256").update(bytes).digest("hex") };
  client.readReply = (method, body) => method === "library" ? json({ items: [fileRow(target)] }) : fileReply(target, bytes, Number(body.offset));
  const received = await readFileBytes(client, target, () => true);
  expect(received.length).toBe(bytes.length);
  expect(createHash("sha256").update(received).digest("hex")).toBe(target.sha256);
  expect(client.reads[2]).toEqual({ method: "readFile", body: { botId: target.botId, entryId: "loaded_entry", fileId: target.id, offset: CHUNK } });
  target.sha256 = "0".repeat(64);
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
});

test("an empty Bot file is authorized at offset zero and verified as the empty SHA-256", async () => {
  const client = new FakeClient();
  const target = { ...attachment(new Uint8Array()), kind: "file" as const, id: "dddddddd-dddd-4ddd-8ddd-dddddddddddd", key: "file:loaded_entry:dddddddd-dddd-4ddd-8ddd-dddddddddddd", entryId: "loaded_entry", name: "empty.txt", sha256: createHash("sha256").update(new Uint8Array()).digest("hex") };
  client.readReply = (method, body) => method === "library" ? json({ items: [fileRow(target)] }) : fileReply(target, new Uint8Array(), Number(body.offset));
  expect((await readFileBytes(client, target, () => true)).length).toBe(0);
  expect(client.reads.map(read => read.method)).toEqual(["library", "readFile"]);
  expect(client.reads[1].body.offset).toBe(0);
});

test("readFile rejects a shifted chunk target without treating it as content", async () => {
  const client = new FakeClient(); const bytes = Buffer.from("file content");
  const target = { ...attachment(bytes), kind: "file" as const, key: `file:user_entry:${attachment(bytes).id}`, sha256: createHash("sha256").update(bytes).digest("hex") };
  client.readReply = method => method === "library" ? json({ items: [fileRow(target)] }) : fileReply({ ...target, entryId: "wrong_entry" }, bytes);
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
  expect(client.reads.length).toBe(2);
});

test("bridge refusal of an unloaded entry remains a connection gap without retry", async () => {
  const client = new FakeClient(); const bytes = Buffer.from("unloaded file");
  const target = { ...attachment(bytes), kind: "file" as const, key: `file:user_entry:${attachment(bytes).id}`, sha256: createHash("sha256").update(bytes).digest("hex") };
  client.readReply = method => {
    if (method === "library") return json({ items: [fileRow(target)] });
    throw new Error("当前桥尚未接通未加载历史 entry 的文件读取");
  };
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
  expect(client.reads.map(read => read.method)).toEqual(["library", "readFile"]);
});

test("bitmap preflight rejects HTML/SVG and oversized pixels before native decode", async () => {
  expect(dimensions(PNG)).toEqual({ mime: "image/png", width: 1, height: 1 });
  expect(() => dimensions(Buffer.from('<svg width="1" height="1"/>'))).toThrow();
  expect(() => dimensions(Buffer.from(HTML))).toThrow();
  const huge = Buffer.from(PNG); huge.writeUInt32BE(12001, 16);
  expect(() => dimensions(huge)).toThrow();
  const client = new FakeClient(); const target = attachment();
  expect((await readPicture(client, target, () => true)).mime).toBe("image/png");
  expect(target.sha256).toBe(null);
});

test("retiring a Bot-file read discards the in-flight chunk and schedules no following chunk", async () => {
  const client = new FakeClient(); const bytes = Buffer.alloc(CHUNK + 7, 1);
  const target = { ...attachment(bytes), kind: "file" as const, name: "notes.txt", key: "file:user_entry:cccccccc-cccc-4ccc-8ccc-cccccccccccc", sha256: createHash("sha256").update(bytes).digest("hex") };
  const pending = deferred<Json>(); let active = true;
  client.readReply = method => method === "library" ? json({ items: [fileRow(target)] }) : pending.promise;
  const reading = readFileBytes(client, target, () => active);
  await Promise.resolve(); await Promise.resolve();
  expect(client.reads.filter(read => read.method === "readFile").length).toBe(1);
  active = false; pending.resolve(fileReply(target, bytes));
  await expect(reading).rejects.toThrow();
  expect(client.reads.filter(read => read.method === "readFile").length).toBe(1);
});

test("Library duplicates and same-Bot generation loss refuse the exact file target", async () => {
  const client = new FakeClient(); const bytes = Buffer.from("file");
  const target = { ...attachment(bytes), kind: "file" as const, name: "notes.txt", key: "file:user_entry:cccccccc-cccc-4ccc-8ccc-cccccccccccc", sha256: createHash("sha256").update(bytes).digest("hex") };
  client.readReply = () => json({ items: [fileRow(target), fileRow(target)] });
  await expect(readFileBytes(client, target, () => true)).rejects.toThrow();
  expect(client.reads.some(read => read.method === "readFile")).toBe(false);
  const pending = deferred<Json>();
  client.readReply = method => method === "library" ? json({ items: [fileRow(target)] }) : pending.promise;
  const reading = readFileBytes(client, target, () => true); await Promise.resolve(); await Promise.resolve();
  client.generation = "1"; client.projectReads(); pending.resolve(fileReply(target, bytes));
  await expect(reading).rejects.toThrow();
});

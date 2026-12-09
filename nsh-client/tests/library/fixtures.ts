import { Buffer } from "buffer";
import { createHash } from "crypto";
import type { FeatureClient, FeatureIdentity, Json, JsonObject, MutationResult } from "../../src/features/contracts";
import { CHUNK, json, type Artifact, type FileItem } from "../../src/features/library/model";
import { receiveLibraryReadState } from "../../src/features/library/read-state";

export const BOT = "library_bot";
export const ARTIFACT_ID = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
export const SESSION = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
export const UPLOAD = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
export const HTML = "<!doctype html><html><body><h1>Library fixture</h1><p>Local content</p></body></html>";
export const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aD1sAAAAASUVORK5CYII=", "base64");

export function artifact(html = HTML, overrides: Partial<Artifact> = {}): Artifact {
  return { id: ARTIFACT_ID, botId: BOT, entryId: "card_current", title: "Library report", createdAt: 1000, updatedAt: 2000,
    size: Buffer.byteLength(html, "utf8"), sha256: createHash("sha256").update(html).digest("hex"), rev: 1, ...overrides };
}

export function attachment(bytes: Uint8Array = PNG): FileItem {
  return { kind: "attachment", key: `attachment:user_entry:${UPLOAD}`, at: 1500, botId: BOT, entryId: "user_entry", id: UPLOAD, name: "photo.png", size: bytes.length, sha256: null };
}

export function fileRow(file: FileItem): Json {
  return json({ kind: file.kind, at: file.at, entryId: file.entryId, file: { id: file.id, name: file.name, size: file.size, ...(file.sha256 ? { sha256: file.sha256 } : {}) } });
}

export function botFile(): FileItem {
  return { kind: "file", key: `file:agent_entry:${UPLOAD}`, at: 1500, botId: BOT, entryId: "agent_entry", id: UPLOAD,
    name: "notes.txt", size: 0, sha256: createHash("sha256").update(new Uint8Array()).digest("hex") };
}

export function botFileSaved(target: JsonObject): JsonObject {
  return { outcome: "saved", target: { botId: target.botId, entryId: target.entryId, fileId: target.id,
    name: target.name, size: target.size, sha256: target.sha256 } };
}

export function uploadReply(target: FileItem, bytes: Uint8Array = PNG, generation = "0"): Json {
  return json({ size: target.size, data: Buffer.from(bytes).toString("base64"), integrity: "size-and-chunks-no-server-hash",
    target: { botId: target.botId, generation, entryId: target.entryId, uploadId: target.id, name: target.name, size: target.size } });
}

export function fileReply(target: FileItem, bytes: Uint8Array, offset = 0): Json {
  return json({ size: target.size, data: Buffer.from(bytes).subarray(offset, offset + CHUNK).toString("base64"), integrity: "chunk-only-verify-whole-file-sha256",
    target: { entryId: target.entryId, fileId: target.id, name: target.name, size: target.size, sha256: target.sha256, offset } });
}

export function card(overrides: JsonObject = {}): JsonObject {
  return { id: "card_old", botId: BOT, kind: "agent", data: { final: true, author: "routine_actor", artifact: { id: ARTIFACT_ID, title: "Old card title", updatedAt: 1000 } }, ...overrides };
}

export function deferred<Value>() {
  let resolve!: (value: Value) => void;
  let reject!: (reason: Error) => void;
  const promise = new Promise<Value>((accept, refuse) => { resolve = accept; reject = refuse; });
  return { promise, resolve, reject };
}

export async function settle(): Promise<void> { for (let turn = 0; turn < 32; turn++) await Promise.resolve(); }

export class FakeClient implements FeatureClient {
  generation = "0";
  selected: string | null = BOT;
  connected = true;
  html = HTML;
  current = artifact();
  extras: Json[] = [];
  reads: { method: string; body: JsonObject }[] = [];
  mutations: { method: string; body: JsonObject; label: string }[] = [];
  notices: string[] = [];
  artifactSaves: { requestId: string; artifact: JsonObject }[] = [];
  artifactSaveReply: ((requestId: string, artifact: JsonObject) => Promise<JsonObject>) | null = null;
  artifactSaveCancels: { requestId: string; generation: string }[] = [];
  artifactOpens: { requestId: string; artifact: JsonObject }[] = [];
  artifactOpenReply: ((requestId: string, artifact: JsonObject) => Promise<JsonObject>) | null = null;
  artifactOpenCancels: { requestId: string; generation: string }[] = [];
  botFileSaves: { requestId: string; target: JsonObject }[] = [];
  botFileSaveReply: ((requestId: string, target: JsonObject) => Promise<JsonObject>) | null = null;
  botFileSaveCancels: { requestId: string; generation: string }[] = [];
  readReply: ((method: string, body: JsonObject) => Promise<Json> | Json) | null = null;
  mutateReply: ((method: string, body: JsonObject) => Promise<MutationResult> | MutationResult) | null = null;
  constructor() { this.projectReads(); }
  projectReads(mainChat = true): void {
    receiveLibraryReadState(this, { sessionId: SESSION, generation: this.generation, contextKey: JSON.stringify([SESSION, this.generation, this.selected, mainChat]), mainChat, readArtifact: "whole-v1", readUpload: "whole-v1", readFile: "library-entry-chunks-v1" });
  }
  online(): boolean { return this.connected; }
  botId(): string | null { return this.selected; }
  botConfig(): JsonObject { return {}; }
  context(): FeatureIdentity | null { return this.connected ? { sessionId: SESSION, generation: this.generation, botId: this.selected, mainChat: true, selectionGeneration: "0" } : null; }
  async saveArtifact(requestId: string, artifact: JsonObject): Promise<JsonObject> {
    this.artifactSaves.push({ requestId, artifact });
    return this.artifactSaveReply ? this.artifactSaveReply(requestId, artifact) : json({ outcome: "saved", fileName: "Library report.html" }) as JsonObject;
  }
  cancelArtifactSave(requestId: string, generation: string): boolean {
    this.artifactSaveCancels.push({ requestId, generation }); return true;
  }
  async openArtifactInBrowser(requestId: string, artifact: JsonObject): Promise<JsonObject> {
    this.artifactOpens.push({ requestId, artifact });
    return this.artifactOpenReply ? this.artifactOpenReply(requestId, artifact) : { outcome: "opened",
      target: { botId: artifact.botId, artifactId: artifact.id, size: artifact.size, sha256: artifact.sha256 } };
  }
  cancelArtifactOpen(requestId: string, generation: string): boolean {
    this.artifactOpenCancels.push({ requestId, generation }); return true;
  }
  async saveBotFile(requestId: string, target: JsonObject): Promise<JsonObject> {
    this.botFileSaves.push({ requestId, target });
    return this.botFileSaveReply ? this.botFileSaveReply(requestId, target) : botFileSaved(target);
  }
  cancelBotFileSave(requestId: string, generation: string): boolean {
    this.botFileSaveCancels.push({ requestId, generation }); return true;
  }
  notify(message: string): void { this.notices.push(message); }
  list(): Json { return json({ items: [{ kind: "artifact", at: this.current.updatedAt, artifact: this.current }, ...this.extras] }); }
  document(): Json {
    return json({ target: { botId: this.current.botId, generation: this.generation, artifact: this.current }, integrity: "sha256", size: this.current.size, data: Buffer.from(this.html).toString("base64") });
  }
  async read(method: string, body: JsonObject): Promise<Json> {
    this.reads.push({ method, body });
    if (this.readReply) return this.readReply(method, body);
    if (method === "library") return this.list();
    if (method === "readArtifact") return this.document();
    if (method === "readUpload") return uploadReply(attachment(), PNG, this.generation);
    throw new Error(`Unexpected read: ${method}`);
  }
  async mutate(method: string, body: JsonObject, label: string): Promise<MutationResult> {
    this.mutations.push({ method, body, label });
    if (this.mutateReply) return this.mutateReply(method, body);
    this.current = { ...this.current, title: String(body.title), rev: this.current.rev + 1 };
    return { id: "rename_receipt", outcome: "succeeded", message: "标题已保存" };
  }
}

import { createStore, type NativeSession } from "../../src/app/store";
import { createConversation } from "../../src/app/conversation";
import { readContext } from "../../src/app/protocol";
import { UPLOAD_CHUNK_BYTES } from "../../src/app/uploads";
import { MAX_FILE_BYTES } from "../../src/features/chat/session";
import { string, type JsonObject } from "../../src/features/contracts";

export const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));
export const file = (name: string) => new File(["abc"], name, { type: "text/plain" });

class UploadSession implements NativeSession {
  generation = "1";
  botId = "owner";
  online = true;
  failedName = "";
  rejectDrop = false;
  calls: { name: string; body: JsonObject }[] = [];
  stages = new Map<string, { name: string; size: number; type: string }>();
  commands: JsonObject = {};
  private sequence = 0;

  snapshot(): JsonObject {
    return { online: this.online, selectedBot: this.botId, selectedThread: null, historyGeneration: this.generation,
      bots: ["owner", "other"].map(id => ({ id, name: id, config: {} })), messages: [], threadMessages: [], sendReceipts: [] };
  }

  poll(): JsonObject {
    return { contract: 1, sessionId: "unused-upload-fixture", generation: this.generation, selecting: false, closed: false,
      commands: { ...this.commands }, snapshot: this.snapshot() };
  }

  command(name: string, body: JsonObject): JsonObject {
    this.calls.push({ name, body: { ...body } });
    if (name === "ackCommand") { delete this.commands[string(body.id)]; return { ok: true }; }
    const id = String(++this.sequence);
    const base = { command: name, generation: this.generation, context: readContext(this.snapshot(), true), pending: false };
    if (!this.online || body.botId !== this.botId || body.generation !== this.generation) return { ok: false, error: { message: "Stale upload target" } };
    if (name === "beginUpload") {
      if (body.name === this.failedName || this.stages.size >= 8) this.commands[id] = { ...base, ok: false, error: { message: "Scripted stage refusal" } };
      else {
        const uploadId = `stage-${id}`;
        this.stages.set(uploadId, { name: string(body.name), size: Number(body.size), type: string(body.type) });
        this.commands[id] = { ...base, ok: true, kind: "uploadStage", uploadId, chunkLimit: UPLOAD_CHUNK_BYTES, fileLimit: MAX_FILE_BYTES };
      }
    } else if (name === "dropUpload") {
      const removed = !this.rejectDrop && this.stages.delete(string(body.uploadId));
      this.commands[id] = { ...base, ok: removed, ...(removed ? {} : { error: { message: "Scripted local release refusal" } }) };
    } else throw new Error(`Unexpected command: ${name}`);
    return { ok: true, requestId: id };
  }

  async uploadChunk(body: JsonObject, bytes: Uint8Array): Promise<JsonObject> {
    const stage = this.stages.get(string(body.uploadId));
    if (!stage || bytes.length !== stage.size || body.offset !== 0) throw new Error("Unexpected fixture chunk");
    return { ok: true, sessionId: "unused-upload-fixture", generation: this.generation, context: readContext(this.snapshot(), true),
      botId: this.botId, uploadId: body.uploadId, offset: stage.size, done: true, attachment: { id: body.uploadId, ...stage } };
  }

  async read(): Promise<never> { throw new Error("No Host reads allowed in upload lifetime fixture"); }
  close(): void {}
}

export function createUploadFixture() {
  const native = new UploadSession();
  const store = createStore(native);
  const conversation = createConversation(store);
  return { native, store, conversation, session: store.chatSession, target: conversation.target()! };
}

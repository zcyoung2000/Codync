import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createStore, type NativeSession } from "../../src/app/store";
import { createConversation } from "../../src/app/conversation";
import { mutationScope, mutationTarget, readContext } from "../../src/app/protocol";
import { UPLOAD_CHUNK_BYTES } from "../../src/app/uploads";
import { array, object, string, type JsonObject } from "../../src/features/contracts";
import { Button } from "../../src/ui/Button";

class PreparedSession implements NativeSession {
  generation = "1";
  thread = false;
  talkFiles = true;
  rejectSend = false;
  deferSendCommand = false;
  lastSendCommandId = "";
  sendOutcome = "Sent";
  confirmedMessage = false;
  forgedUpload = false;
  lateUpload = false;
  forgedAction = false;
  commands: JsonObject = {};
  calls: { name: string; body: JsonObject }[] = [];
  apiReceipts: JsonObject[] = [];
  messageText = "canonical fixture text";
  messageRevision = 7;
  messageFinal = true;
  chunks: { offset: number; length: number }[] = [];
  sendReceipts: JsonObject[] = [];
  private sequence = 0;
  private size = 0;
  private name = "";
  private mediaType = "";
  private uploadId = "fixture-stage";
  snapshot(): JsonObject {
    const owner = this.thread ? "task-thread" : "owner";
    return { online: true, selectedBot: "owner", selectedThread: this.thread ? { botId: "owner", taskId: "task", threadId: "task-thread" } : null,
      historyGeneration: "history", bots: [{ id: "owner", name: "Fixture Bot", status: "working", config: { work: [{ id: "task", thread: "task-thread", talk: true, talkFiles: this.talkFiles }] } }],
      messages: this.thread ? [] : [this.message(owner), { id: "permission", botId: owner, seq: 2, rev: null, kind: "permission", data: { rev: 900, status: "pending", options: [{ optionId: "allow" }] } },
        ...this.confirmedMessage ? [{ id: "canonical-user", botId: owner, seq: 4, rev: 20, kind: "user", data: { clientNonce: "fixture-nonce" } }] : []],
      threadMessages: this.thread ? [this.message(owner), { id: "queue", botId: owner, seq: 3, rev: 17, kind: "user", data: { status: "queued" } }] : [], apiReceipts: this.apiReceipts,
      sendReceipts: this.sendReceipts, responseState: "streaming" };
  }
  private message(owner: string): JsonObject { return { id: "entry", botId: owner, seq: 1, rev: this.messageRevision, kind: "agent", text: this.messageText, data: { final: this.messageFinal, author: owner } }; }
  poll(): JsonObject { return { contract: 1, sessionId: "prepared-fixture", generation: this.generation, selecting: false, commands: this.commands, snapshot: this.snapshot() }; }
  command(name: string, body: JsonObject): JsonObject {
    if (name === "ackCommand") { delete this.commands[string(body.id)]; return { ok: true }; }
    const id = String(++this.sequence);
    this.calls.push({ name, body });
    const base = { command: name, generation: this.generation, context: body.generation === undefined ? null : readContext(this.snapshot(), true), pending: false };
    if (name === "beginUpload") {
      this.size = Number(body.size); this.name = string(body.name); this.mediaType = string(body.type);
      this.commands[id] = { ...base, ok: true, kind: "uploadStage", uploadId: this.uploadId, chunkLimit: UPLOAD_CHUNK_BYTES, fileLimit: 20 * 1024 * 1024 };
    } else if (name === "send") {
      if (this.rejectSend) this.commands[id] = { ...base, ok: false, error: { code: "command", message: "known pre-dispatch refusal" } };
      else if (this.deferSendCommand) {
        this.lastSendCommandId = id;
        this.commands[id] = { ...base, pending: true };
      }
      else {
        this.commands[id] = { ...base, ok: true, kind: "enqueued", runtimeId: id };
        this.sendReceipts.push({ id, botId: this.thread ? "task-thread" : "owner", nonce: "fixture-nonce", outcome: this.sendOutcome });
      }
    } else if (name === "api") {
      const request = object(body.body);
      this.commands[id] = { ...base, ok: true, kind: "featureAction", method: body.method, scope: mutationScope(string(body.method), request),
        target: this.forgedAction ? { ...mutationTarget(request), entryId: "other" } : mutationTarget(request), outcome: "succeeded", evidence: { kind: "accepted" }, message: "Host accepted request" };
    } else if (name === "startThread") {
      this.commands[id] = { ...base, ok: true, kind: "enqueued", runtimeId: id };
      this.apiReceipts.push({ id, botId: body.botId ?? null, outcome: "Succeeded", message: "fixture thread created" });
    } else this.commands[id] = { ...base, ok: true, kind: "enqueued", runtimeId: null };
    return { ok: true, requestId: id };
  }
  resolveDeferredSendCommand(): void {
    const commandId = this.lastSendCommandId;
    this.commands[commandId] = { ...object(this.commands[commandId]), pending: false, ok: true, kind: "enqueued", runtimeId: `runtime-${commandId}` };
    this.sendReceipts.push({ id: `runtime-${commandId}`, botId: this.thread ? "task-thread" : "owner", nonce: "fixture-nonce", outcome: "Unknown" });
  }
  async uploadChunk(body: JsonObject, bytes: Uint8Array): Promise<JsonObject> {
    const generation = this.generation;
    const context = readContext(this.snapshot(), true);
    const offset = Number(body.offset);
    this.chunks.push({ offset, length: bytes.length });
    if (this.lateUpload) this.generation = "2";
    const end = offset + bytes.length;
    return { ok: true, sessionId: "prepared-fixture", generation, context, botId: "owner", uploadId: body.uploadId, offset: end, done: end === this.size,
      attachment: end === this.size ? { id: this.forgedUpload ? "other" : this.uploadId, name: this.name, size: this.size, type: this.mediaType } : null };
  }
  async read(): Promise<unknown> { throw new Error("fixture has no Host"); }
  close(): void {}
}

function PreparedChatFixture() {
  const native = new PreparedSession();
  const store = createStore(native);
  const conversation = createConversation(store);
  const result = signal("");
  cleanup(store.close);
  const run = (operation: () => Promise<unknown>) => { result.set("running"); void operation().then(value => result.set(JSON.stringify(value))).catch(error => result.set(`error:${String(error)}`)); };
  const target = () => conversation.target()!;
  const smallFile = () => new File([new Uint8Array([1, 2, 3])], "notes.txt", { type: "text/plain" });
  return <View class="flex-1 gap-2 bg-background p-5">
    <Button label="Upload slices and quote" onPress={() => run(async () => {
      const file = new File([new Uint8Array(UPLOAD_CHUNK_BYTES + 3)], "notes.txt", { type: "text/plain" });
      const upload = await conversation.stageUpload(target(), file);
      const sent = await conversation.send(target(), "reply", [upload], { id: "entry", author: "owner", text: "canonical fixture text" });
      return { chunks: native.chunks, upload, outcome: sent.outcome, payload: native.calls.find(call => call.name === "send")?.body };
    })} />
    <Button label="Zero byte file" onPress={() => run(async () => { const file = await conversation.stageUpload(target(), new File([], "empty.txt")); return { size: file.size, chunks: native.chunks }; })} />
    <Button label="Forged upload proof" onPress={() => run(async () => {
      native.forgedUpload = true;
      try { await conversation.stageUpload(target(), smallFile()); return "incorrectly-accepted"; } catch { return { rejected: true, chunks: native.chunks.length, sends: native.calls.filter(call => call.name === "send").length }; }
    })} />
    <Button label="Late upload identity" onPress={() => run(async () => {
      native.lateUpload = true;
      try { await conversation.stageUpload(target(), smallFile()); return "incorrectly-accepted"; } catch { return { rejected: true, chunks: native.chunks.length, sends: native.calls.filter(call => call.name === "send").length }; }
    })} />
    <Button label="Card metadata" onPress={() => run(async () => {
      const response = await conversation.action(target(), { kind: "permission", entry: { botId: "owner", id: "permission", seq: 2 }, optionId: "allow" });
      return { outcome: response.outcome, evidence: response.evidence, request: object(native.calls.find(call => call.name === "api")?.body.body), rev: conversation.messages().find(entry => entry.id === "permission")?.rev ?? null };
    })} />
    <Button label="Create thread from exact entry" onPress={() => run(async () => {
      const receipt = await conversation.createThreadFromEntry!(target(), { botId: "owner", id: "entry", seq: 1 }, "canonical fixture text", 7, "Summarize facts");
      const call = native.calls.find(item => item.name === "startThread");
      return { outcome: receipt.outcome, method: call?.name ?? "", body: call?.body ?? {} };
    })} />
    <Button label="Changed quote refuses thread" onPress={() => run(async () => {
      native.messageText = "updated fixture content"; native.messageRevision = 8; store.tick();
      const receipt = await conversation.createThreadFromEntry!(target(), { botId: "owner", id: "entry", seq: 1 }, "canonical fixture text", 7, "Summarize facts");
      return { outcome: receipt.outcome, startThreadCalls: native.calls.filter(item => item.name === "startThread").length };
    })} />
    <Button label="Nonfinal source refuses thread" onPress={() => run(async () => {
      native.messageFinal = false; store.tick();
      const receipt = await conversation.createThreadFromEntry!(target(), { botId: "owner", id: "entry", seq: 1 }, "canonical fixture text", 7, "Summarize facts");
      return { outcome: receipt.outcome, startThreadCalls: native.calls.filter(item => item.name === "startThread").length };
    })} />
    <Button label="Oversized instruction refuses thread" onPress={() => run(async () => {
      const receipt = await conversation.createThreadFromEntry!(target(), { botId: "owner", id: "entry", seq: 1 }, "canonical fixture text", 7, "x".repeat(4_001));
      return { outcome: receipt.outcome, startThreadCalls: native.calls.filter(item => item.name === "startThread").length };
    })} />
    <Button label="Thread queue owner" onPress={() => run(async () => {
      native.thread = true; native.talkFiles = false; store.tick();
      const response = await conversation.action(target(), { kind: "unqueue", entry: { botId: "task-thread", id: "queue", seq: 3 } });
      return { outcome: response.outcome, request: object(native.calls.find(call => call.name === "api")?.body.body), talk: conversation.activity().talk, talkFiles: conversation.activity().talkFiles };
    })} />
    <Button label="Forged card receipt" onPress={() => run(async () => {
      native.forgedAction = true;
      const response = await conversation.action(target(), { kind: "permission", entry: { botId: "owner", id: "permission", seq: 2 }, optionId: "allow" });
      return { outcome: response.outcome, retained: store.mutationReceipts().filter(receipt => receipt.outcome === "unknown").length, commands: Object.keys(native.commands).length };
    })} />
    <Button label="Predispatch refusal" onPress={() => run(async () => {
      native.rejectSend = true;
      const first = await conversation.send(target(), "first", [], null);
      native.rejectSend = false;
      const second = await conversation.send(target(), "new explicit intent", [], null);
      return { first: first.outcome, second: second.outcome, sends: native.calls.filter(call => call.name === "send").length };
    })} />
    <Button label="Review after epoch change" onPress={() => run(async () => {
      const original = { ...target() };
      native.sendOutcome = "Unknown";
      const sent = await conversation.send(original, "first", [], null);
      native.generation = "2"; native.confirmedMessage = true; store.tick();
      const receipt = await conversation.reviewSend(original, sent.id);
      return { outcome: receipt.outcome, epoch: receipt.target.epoch, confirmations: native.calls.filter(call => call.name === "confirmUnknownSend").length, sends: native.calls.filter(call => call.name === "send").length };
    })} />
    <Button label="Review delayed send admission" onPress={() => run(async () => {
      native.deferSendCommand = true; native.sendOutcome = "Unknown";
      const sending = conversation.send(target(), "one original message", [], null);
      await new Promise(resolve => setTimeout(resolve, 100));
      const commandId = native.lastSendCommandId;
      native.confirmedMessage = true; native.resolveDeferredSendCommand(); store.tick();
      const reviewed = await conversation.reviewSend(target(), `command:${commandId}`);
      const reviewedAgain = await conversation.reviewSend(target(), `command:${commandId}`);
      const confirm = native.calls.find(call => call.name === "confirmUnknownSend");
      native.confirmedMessage = false; store.tick();
      const original = await sending;
      return { commandId, reviewId: reviewed.id, commandIdOnReceipt: reviewed.commandId, confirmationId: confirm?.body.id, review: reviewed.outcome, again: reviewedAgain.outcome, sameRuntimeId: reviewedAgain.id === reviewed.id, original: original.outcome, sends: native.calls.filter(call => call.name === "send").length };
    })} />
    <Button label="Restored receipt review" onPress={() => run(async () => {
      native.confirmedMessage = true;
      native.sendReceipts = [{ id: "restored-42", botId: "owner", nonce: "fixture-nonce", outcome: "Unknown" }];
      store.tick();
      await new Promise(resolve => setTimeout(resolve, 50));
      const receipt = await conversation.reviewSend(target(), "restored-42");
      return { outcome: receipt.outcome, confirmations: native.calls.filter(call => call.name === "confirmUnknownSend").length, sends: native.calls.filter(call => call.name === "send").length, retained: store.chatSession.sendState(target()).unknown };
    })} />
    <Text testID="prepared-result">{result()}</Text>
    <Text>{array(store.snapshot().messages).length} fixture entries · 无网络</Text>
  </View>;
}

mount(() => <Window id="main"><PreparedChatFixture /></Window>);

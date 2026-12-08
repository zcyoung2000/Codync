import { createStore, type NativeSession } from "../../src/app/store";
import { createConversation } from "../../src/app/conversation";
import { readContext } from "../../src/app/protocol";
import { string, type JsonObject } from "../../src/features/contracts";

export const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

class StopSession implements NativeSession {
  generation = "1";
  botId = "bot-original";
  status = "working";
  missingRuntimeId = false;
  receipts: JsonObject[] = [];
  commands: JsonObject = {};
  calls: { name: string; body: JsonObject }[] = [];
  lastRuntimeId = "";
  private sequence = 0;

  snapshot(): JsonObject {
    return { online: true, selectedBot: this.botId, selectedThread: null, historyGeneration: this.generation,
      bots: ["bot-original", "bot-other"].map(id => ({ id, name: id, status: this.status, config: {} })),
      messages: [], threadMessages: [], apiReceipts: this.receipts.map(receipt => ({ ...receipt })), sendReceipts: [] };
  }

  poll(): JsonObject {
    return { contract: 1, sessionId: "stop-review-fixture", closed: false, selecting: false, generation: this.generation,
      commands: { ...this.commands }, snapshot: this.snapshot() };
  }

  command(name: string, body: JsonObject): JsonObject {
    this.calls.push({ name, body: { ...body } });
    if (name === "ackCommand") { delete this.commands[string(body.id)]; return { ok: true }; }
    const id = String(++this.sequence);
    const identity = { command: name, generation: this.generation, pending: false,
      context: body.generation === undefined ? null : readContext(this.snapshot(), true) };
    if (name === "stop") {
      this.lastRuntimeId = String(100 + this.sequence);
      this.commands[id] = { ...identity, ok: true, kind: "enqueued", runtimeId: this.missingRuntimeId ? null : this.lastRuntimeId };
    } else if (name === "ackApi") {
      this.receipts = this.receipts.filter(receipt => receipt.id !== body.id);
      this.commands[id] = { ...identity, ok: true };
    } else throw new Error(`Unexpected fixture command: ${name}`);
    return { ok: true, requestId: id };
  }

  publish(outcome: string, changes: JsonObject = {}): void {
    this.receipts = [{ id: this.lastRuntimeId, botId: "bot-original", label: "stop", outcome, message: "Scripted original stop receipt", ...changes }];
  }

  async read(): Promise<never> { throw new Error("No Host reads permitted in stop fixture"); }
  close(): void {}
}

export function createStopFixture() {
  const native = new StopSession();
  const store = createStore(native);
  const conversation = createConversation(store);
  const session = store.chatSession;
  const timeoutNextReceipt = () => {
    const original = store.wait;
    store.wait = () => {
      store.wait = original;
      return Promise.reject(new Error("Simulated local receipt wait timeout"));
    };
  };
  const unknownStop = async () => {
    timeoutNextReceipt();
    await session.stop(conversation, conversation.target()!, true);
  };
  return { native, store, conversation, session, timeoutNextReceipt, unknownStop };
}

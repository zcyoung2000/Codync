import { createStore, type NativeSession } from "../../src/app/store";
import { createConversation } from "../../src/app/conversation";
import { readContext } from "../../src/app/protocol";
import { object, string, type JsonObject } from "../../src/features/contracts";

export const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));

export function createReceiptFixture() {
  const results: JsonObject = {};
  const receipts: JsonObject[] = [];
  const calls: { name: string; body: JsonObject }[] = [];
  const snapshot = (): JsonObject => ({ online: true, selectedBot: "bot-a", selectedThread: null, historyGeneration: "1",
    bots: [{ id: "bot-a", name: "Original Bot", config: {} }], messages: [], threadMessages: [], sendReceipts: receipts });
  let sequence = 0;
  const native: NativeSession = {
    poll: () => ({ contract: 1, sessionId: "failed-send-fixture", connected: true, closed: false, generation: "1", selecting: false, commands: { ...results }, snapshot: snapshot() }),
    command(name, body) {
      calls.push({ name, body: { ...body } });
      if (name === "ackCommand") { delete results[string(body.id)]; return { ok: true }; }
      const id = String(++sequence);
      if (name !== "send" && name !== "ackSend") throw new Error(`Unexpected command: ${name}`);
      if (name === "ackSend") receipts.splice(0);
      results[id] = { command: name, generation: "1", context: body.generation === undefined ? null : readContext(snapshot(), true), pending: false, ok: true,
        ...(name === "send" ? { kind: "enqueued", runtimeId: "100" } : {}) };
      return { ok: true, requestId: id };
    },
    read: async () => { throw new Error("Host reads prohibited"); },
    close: () => {},
  };
  const store = createStore(native);
  const conversation = createConversation(store);
  const publishFailure = () => {
    receipts.push({ id: "100", botId: "bot-a", nonce: "original-nonce", outcome: "Rejected" });
    store.tick();
  };
  return { store, conversation, calls, publishFailure, retained: () => object(receipts[0]) };
}

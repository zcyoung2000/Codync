import { expect, test } from "nsh/test";
import { createStore, type NativeSession } from "../../src/app/store";
import type { JsonObject } from "../../src/features/contracts";

class ComputerSession implements NativeSession {
  busy = false;
  computer: JsonObject | null = { id: "computer-a", name: "This computer" };
  poll(): JsonObject {
    if (this.busy) return { contract: 1, sessionId: "computer-fixture", busy: true };
    return { contract: 1, sessionId: "computer-fixture", generation: "1", closed: false, selecting: false,
      snapshot: { online: true, computer: this.computer, selectedBot: null, selectedThread: null, historyGeneration: "1", bots: [], messages: [] } };
  }
  command(): JsonObject { return { ok: false, error: { message: "unused" } }; }
  read(): Promise<JsonObject> { return Promise.reject(new Error("unused")); }
  close(): void {}
}

test("computer metadata follows the current poll and clears while poll is busy or closed", () => {
  const native = new ComputerSession();
  const store = createStore(native);
  expect(store.computer()).toEqual({ id: "computer-a", name: "This computer" });
  native.computer = { id: "computer-a", name: "Workshop" };
  store.tick();
  expect(store.computer()).toEqual({ id: "computer-a", name: "Workshop" });
  native.busy = true;
  store.tick();
  expect(store.computer()).toBe(null);
  native.busy = false;
  store.tick();
  expect(store.computer()).toEqual({ id: "computer-a", name: "Workshop" });
  store.close();
  expect(store.computer()).toBe(null);
});

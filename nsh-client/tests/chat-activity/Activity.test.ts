import { expect, test } from "nsh/test";
import { createConversation } from "../../src/app/conversation";
import { createStore, type NativeSession } from "../../src/app/store";
import type { JsonObject } from "../../src/features/contracts";

const selectedThread = { botId: "bot-a", taskId: "task-a", threadId: "thread-a" };

class ActivitySession implements NativeSession {
  status = "idle";
  taskStatus = "done";
  taskPresent = true;
  thread = false;
  talk = true;
  online = true;
  responseState = "idle";
  responseBotId: string | null = null;
  commands: string[] = [];

  poll(): JsonObject {
    return { contract: 1, sessionId: "activity-fixture", generation: "1", closed: false, selecting: false, commands: {}, snapshot: {
      online: this.online, selectedBot: "bot-a", selectedThread: this.thread ? selectedThread : null, historyGeneration: "1",
      responseState: this.responseState, responseBotId: this.responseBotId,
      bots: [{ id: "bot-a", name: "Fixture Bot", status: this.status, config: { work: this.taskPresent ? [
        { id: "task-a", thread: "thread-a", status: this.taskStatus, talk: this.talk, talkFiles: false },
      ] : [] } }],
    } };
  }

  command(name: string): never { this.commands.push(name); throw new Error("This fixture must never dispatch a native command."); }
  async read(): Promise<never> { throw new Error("This fixture has no Host."); }
  close(): void {}
}

function fixture() {
  const native = new ActivitySession();
  const store = createStore(native);
  const conversation = createConversation(store);
  return { native, store, conversation };
}

test("main chat waiting for input remains a live stoppable turn", () => {
  const { native, store, conversation } = fixture();
  try {
    native.status = "needsInput"; store.tick();
    expect(conversation.activity().working).toBe(true);
    expect(conversation.activity().canStop).toBe(true);
    native.status = "idle"; store.tick();
    expect(conversation.activity().working).toBe(false);
    expect(conversation.activity().canStop).toBe(false);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("a readonly thread waiting for approval can still be stopped", () => {
  const { native, store, conversation } = fixture();
  try {
    native.thread = true; native.taskStatus = "needsYou"; native.talk = false; store.tick();
    expect(conversation.activity().talk).toBe(false);
    expect(conversation.activity().working).toBe(true);
    expect(conversation.activity().canStop).toBe(true);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("another Bot stream never enables stop in an idle main chat", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.responseState = "streaming"; native.responseBotId = "bot-b"; store.tick();
    expect(conversation.activity().working).toBe(false);
    expect(conversation.activity().canStop).toBe(false);
    expect(await store.chatSession.stop(conversation, conversation.target()!, true)).toBe(false);
    native.responseBotId = null; store.tick();
    expect(conversation.activity().canStop).toBe(false);
    native.responseBotId = "bot-a"; store.tick();
    expect(conversation.activity().working).toBe(true);
    expect(conversation.activity().canStop).toBe(true);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("a completed thread cannot inherit its parent Bot work or response", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.thread = true; native.status = "working"; native.responseState = "streaming"; native.responseBotId = "bot-a"; store.tick();
    expect(conversation.activity().working).toBe(false);
    expect(await store.chatSession.stop(conversation, conversation.target()!, true)).toBe(false);
    native.responseBotId = "thread-a"; store.tick();
    expect(conversation.activity().working).toBe(true);
    expect(conversation.activity().canStop).toBe(true);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("a missing task association refuses work and stop even with a parent or thread stream", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.thread = true; native.taskPresent = false; native.status = "working"; native.responseState = "streaming"; native.responseBotId = "thread-a"; store.tick();
    expect(conversation.activity().working).toBe(false);
    expect(conversation.activity().canStop).toBe(false);
    expect(await store.chatSession.stop(conversation, conversation.target()!, true)).toBe(false);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

test("disconnect disables stop without erasing the actual work status", async () => {
  const { native, store, conversation } = fixture();
  try {
    native.thread = true; native.taskStatus = "working"; native.online = false; store.tick();
    expect(conversation.activity().working).toBe(true);
    expect(conversation.activity().canStop).toBe(false);
    expect(await store.chatSession.stop(conversation, conversation.target()!, false)).toBe(false);
    native.online = true; store.tick();
    expect(conversation.activity().canStop).toBe(true);
    expect(native.commands).toEqual([]);
  } finally { store.close(); }
});

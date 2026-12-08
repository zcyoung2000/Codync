import { Text, View, cleanup } from "nsh";
import { Button } from "../../src/ui/Button";
import { ChatPage } from "../../src/features/chat/ChatPage";
import type { JsonObject } from "../../src/features/contracts";
import { object, string } from "../../src/features/contracts";
import { createConversation } from "../../src/app/conversation";
import { createStore, type NativeSession } from "../../src/app/store";
import { readContext } from "../../src/app/protocol";

export const threadA = { botId: "owner", taskId: "task-a", threadId: "thread-a" };
export const threadB = { botId: "owner", taskId: "task-b", threadId: "thread-b" };

export function message(id: string, botId: string, seq: number, text = id): JsonObject {
  return { id, botId, seq, kind: "user", text, data: { text } };
}

export class ThreadHistorySession implements NativeSession {
  generation = "1";
  requestId = 0;
  reads: JsonObject[] = [];
  commands: { name: string; payload: JsonObject }[] = [];
  failNext = false;
  holdNext = false;
  held?: { body: JsonObject; context: JsonObject; resolve: (result: unknown) => void };
  snapshot: JsonObject = this.makeSnapshot(threadA, "7", [message("latest-a", threadA.threadId, 200, "Thread A newest")]);

  private makeSnapshot(target: typeof threadA | null, historyGeneration: string, entries: JsonObject[]): JsonObject {
    return { online: true, selectedBot: "owner", selectedThread: target, historyGeneration,
      bots: [{ id: "owner", name: "Fixture Bot", config: { work: [
        { id: "task-a", thread: "thread-a", title: "Thread A", talk: true },
        { id: "task-b", thread: "thread-b", title: "Thread B", talk: true },
      ] } }], threadMessages: target ? entries : [], messages: target ? [] : entries,
      history: { loading: false, initialLoading: false, exhausted: false, error: "" } };
  }

  select(target: typeof threadA | null, historyGeneration: string, entries: JsonObject[]): void {
    this.generation = String(Number(this.generation) + 1);
    this.snapshot = this.makeSnapshot(target, historyGeneration, entries);
  }

  poll(): JsonObject {
    return JSON.parse(JSON.stringify({ contract: 1, sessionId: "thread-history-fixture", generation: this.generation,
      selecting: false, closed: false, commands: {}, snapshot: this.snapshot })) as JsonObject;
  }

  command(name: string, payload: JsonObject): JsonObject {
    this.commands.push({ name, payload });
    throw new Error(`Unexpected command: ${name}`);
  }

  answer(body: JsonObject, context: JsonObject, value: JsonObject, ok = true): JsonObject {
    return { ok, sessionId: "thread-history-fixture", generation: body.generation, requestId: String(++this.requestId),
      botId: "owner", method: "threadHistory", context, request: body,
      scope: { kind: "thread", botId: body.botId, taskId: body.taskId, threadId: body.threadId, cursor: body.cursor },
      ...(ok ? { value } : { error: { message: "fixture history transport failed" } }) };
  }

  page(body: JsonObject): JsonObject {
    const cursor = object(body.cursor);
    if (cursor.beforeSeq === "200") return {
      target: { botId: body.botId, taskId: body.taskId, threadId: body.threadId },
      entries: [message("older-a", string(body.threadId), 100, "Thread A older")],
      nextCursor: { ...cursor, beforeSeq: "100" }, exhausted: false,
    };
    return { target: { botId: body.botId, taskId: body.taskId, threadId: body.threadId }, entries: [], nextCursor: null, exhausted: true };
  }

  async read(method: string, body: JsonObject): Promise<unknown> {
    if (method !== "threadHistory") throw new Error(`Unexpected read: ${method}`);
    const captured = JSON.parse(JSON.stringify(body)) as JsonObject;
    const context = readContext(this.snapshot, true);
    this.reads.push(captured);
    if (this.failNext) { this.failNext = false; return this.answer(captured, context, {}, false); }
    if (this.holdNext) {
      this.holdNext = false;
      return new Promise(resolve => { this.held = { body: captured, context, resolve }; });
    }
    return this.answer(captured, context, this.page(captured));
  }

  release(value?: JsonObject): void {
    const pending = this.held;
    if (!pending) throw new Error("No pending fixture read");
    this.held = undefined;
    pending.resolve(this.answer(pending.body, pending.context, value ?? this.page(pending.body)));
  }

  close(): void {}
}

export function ThreadHistoryFixture() {
  const native = new ThreadHistorySession();
  const store = createStore(native);
  cleanup(() => store.close());
  const conversation = createConversation(store);
  native.failNext = true;
  void conversation.loadOlder(conversation.target()!).catch(() => {});
  const switchTo = (target: typeof threadA | null, generation: string, entries: JsonObject[]) => { native.select(target, generation, entries); store.tick(); };
  return <View class="flex-1">
    <View class="flex-row gap-2">
      <Button label="Fail next page" onPress={() => { native.failNext = true; }} />
      <Button label="Thread B" onPress={() => switchTo(threadB, "8", [message("latest-b", "thread-b", 50)])} />
      <Button label="Main chat" onPress={() => switchTo(null, "9", [message("main", "owner", 1)])} />
    </View>
    <ChatPage client={store.feature} conversation={conversation} />
    <Text testID="history-observation">{JSON.stringify({ ids: conversation.messages().map(entry => entry.id), history: conversation.history() })}</Text>
  </View>;
}

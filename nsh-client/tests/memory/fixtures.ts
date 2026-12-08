import type { FeatureClient, Json, JsonObject, MutationResult } from "../../src/features/contracts";

export const noteHash = "a".repeat(64);

export function memory(botId = "alpha", revision = 5): JsonObject {
  const file = (bot: string | null) => ({ bot, name: "topic.md", description: "主题笔记", tokens: 4,
    deleted: false, version: 10, hash: noteHash, updatedAt: 1000 });
  return {
    shared: true,
    yours: { entries: [{ id: 11, bot: null, text: "共享事实", author: "user", authorBot: null,
      updatedAt: 1000, state: "active", evidence: ["message-shared"] }], used: 4, cap: 400 },
    bot: { entries: [{ id: 22, bot: botId, text: `${botId} 的事实`, author: "bot", authorBot: botId,
      updatedAt: 2000, state: "active", evidence: ["message-bot"] }], used: 8, cap: 800 },
    files: { yours: { files: [file(null)], folder: "/fixture/shared" },
      bot: { files: [file(botId)], folder: `/fixture/${botId}` }, cap: 2000, folderCap: 20 },
    dreams: [{ id: 3, bot: botId, at: 3000, undone: false, added: [{ id: 31, text: "新记忆" }],
      archived: [{ id: 32, text: "旧记忆" }], files: [{ name: "topic.md", shared: false, version: 10 }] }],
    projectMemory: { path: "/fixture/project/MEMORY.md", text: "# 项目记忆\n\n项目笔记正文" }, memoryRev: revision,
  };
}

export function file(botId = "alpha", shared = false): JsonObject {
  return { file: "topic.md", shared, content: "current", hash: noteHash, path: "/fixture/topic.md",
    versions: [
      { id: 10, bot: shared ? null : botId, name: "topic.md", content: "current", author: "bot",
        authorBot: botId, cause: "edit", at: 2000, rev: 5 },
      { id: 9, bot: shared ? null : botId, name: "topic.md", content: null, author: "user",
        authorBot: null, cause: "delete", at: 1000, rev: 4 },
    ],
  };
}

export function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((accept, refuse) => { resolve = accept; reject = refuse; });
  return { promise, resolve, reject };
}

export class FixtureClient implements FeatureClient {
  selected: string | null = "alpha";
  connected = true;
  config: JsonObject = { id: "alpha", backend: "claude", cwd: "/fixture", sharedMemory: true,
    harnessMemory: false, harnessMemoryShared: false, memoryRev: 5 };
  reads: { method: string; body: JsonObject }[] = [];
  mutations: { method: string; body: JsonObject; label: string }[] = [];
  notifications: string[] = [];
  reader: (method: string, body: JsonObject) => Promise<Json> = async (method, body) => method === "memory"
    ? memory(String(body.botId), Number(this.config.memoryRev)) : file(String(body.botId), body.shared === true);
  mutator: () => Promise<MutationResult> = async () => ({ id: "receipt-1", outcome: "succeeded", message: "fixture" });
  online() { return this.connected; }
  botId() { return this.selected; }
  botConfig() { return this.config; }
  read(method: string, body: JsonObject) { this.reads.push({ method, body }); return this.reader(method, body); }
  mutate(method: string, body: JsonObject, label: string) {
    this.mutations.push({ method, body, label });
    return this.mutator();
  }
  notify(message: string) { this.notifications.push(message); }
  select(botId: string) { this.selected = botId; this.config = { ...this.config, id: botId }; }
}

import { expect, test } from "nsh/test";
import { createStore, type NativeSession } from "../../src/app/store";
import type { JsonObject } from "../../src/features/contracts";

const requestId = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const artifact: JsonObject = {
  id: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb", botId: "bot-a", entryId: null,
  title: "Report", size: 3, sha256: "a".repeat(64), createdAt: 1, updatedAt: 2, rev: 1,
};

class SaveSession implements NativeSession {
  cancelled: { requestId: string; generation: string }[] = [];
  reply: JsonObject = { method: "saveArtifact", sessionId: "save-session", requestId, generation: "1",
    botId: "bot-a", artifactId: String(artifact.id), outcome: "saved", fileName: "Report.html" };
  requests: JsonObject[] = [];

  poll(): JsonObject {
    return { contract: 1, sessionId: "save-session", connected: true, closed: false, selecting: false, generation: "1", commands: {},
      snapshot: { online: true, selectedBot: "bot-a", selectedThread: null, historyGeneration: "7", bots: [{ id: "bot-a", config: {} }], messages: [] } };
  }
  command(): JsonObject { throw new Error("No command expected"); }
  async read(): Promise<unknown> { throw new Error("No ordinary read expected"); }
  async saveArtifact(body: JsonObject): Promise<unknown> { this.requests.push(body); return this.reply; }
  cancelArtifactSave(id: string, generation: string): boolean { this.cancelled.push({ requestId: id, generation }); return true; }
  close(): void {}
}

test("saveArtifact accepts the native identity receipt without invented target fields", async () => {
  const native = new SaveSession(); const store = createStore(native);
  try {
    const result = await store.feature.saveArtifact!(requestId, artifact);
    expect(native.requests).toEqual([{ requestId, botId: "bot-a", generation: "1", artifact }]);
    expect(result.outcome).toBe("saved");
    expect(result.artifactId).toBe(artifact.id);
    expect(result.size).toBe(undefined);
    expect(result.sha256).toBe(undefined);
  } finally { store.close(); }
});

test("saveArtifact rejects mismatched echoed Artifact identity and requests native cancellation", async () => {
  const native = new SaveSession(); native.reply = { ...native.reply, artifactId: "cccccccc-cccc-4ccc-8ccc-cccccccccccc" };
  const store = createStore(native);
  try {
    let message = "";
    try { await store.feature.saveArtifact!(requestId, artifact); } catch (error) { message = String(error); }
    expect(message).toContain("回执身份或目标不匹配");
    expect(native.cancelled).toEqual([{ requestId, generation: "1" }]);
  } finally { store.close(); }
});

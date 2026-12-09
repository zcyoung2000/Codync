import { expect, test } from "nsh/test";
import type { JsonObject } from "../../src/features/contracts";
import { canSaveBotFile } from "../../src/features/library/model";
import { LibraryStore } from "../../src/features/library/store";
import { FakeClient, artifact, attachment, botFile, botFileSaved, deferred, fileRow, settle } from "./fixtures";

test("Bot-file save sends exact row metadata and accepts only a complete target receipt", async () => {
  const client = new FakeClient(); const target = botFile(); client.extras = [fileRow(target)];
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); await store.saveBotFile(target);
    expect(client.botFileSaves.length).toBe(1);
    expect(client.botFileSaves[0].target).toEqual({ id: target.id, botId: target.botId, entryId: target.entryId, name: target.name, size: 0, sha256: target.sha256 });
    expect(store.state.notice).toContain("已完整校验并保存");
    client.botFileSaveReply = async () => ({ outcome: "saved", target: { ...botFileSaved(client.botFileSaves[0].target).target as JsonObject, sha256: "a".repeat(64) } });
    await store.saveBotFile(target);
    expect(store.state.error).toContain("回执目标不匹配");
    expect(client.botFileSaves.length).toBe(2);
  } finally { store.dispose(); }
});

test("Bot-file cancellation remains pending until its terminal receipt without duplicate saves", async () => {
  const client = new FakeClient(); const target = botFile(); client.extras = [fileRow(target)];
  const pending = deferred<JsonObject>(); client.botFileSaveReply = () => pending.promise;
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); const saving = store.saveBotFile(target); store.cancelBotFileSave();
    expect(store.state.botFileSave?.phase).toBe("cancelRequested");
    expect(client.botFileSaveCancels).toEqual([{ requestId: client.botFileSaves[0].requestId, generation: "0" }]);
    await store.saveBotFile(target); expect(client.botFileSaves.length).toBe(1);
    pending.resolve({ outcome: "cancelled", reason: "requestCancelled" }); await saving;
    expect(store.state.botFileSave).toBe(null); expect(store.state.notice).toContain("保存已取消");
  } finally { store.dispose(); }
});

test("Bot-file generation changes cancel and discard a late success receipt", async () => {
  const client = new FakeClient(); const target = botFile(); client.extras = [fileRow(target)];
  const pending = deferred<JsonObject>(); client.botFileSaveReply = () => pending.promise;
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); const saving = store.saveBotFile(target);
    client.generation = "1"; client.projectReads(); await settle();
    expect(client.botFileSaveCancels.length).toBeGreaterThan(0);
    pending.resolve(botFileSaved(client.botFileSaves[0].target)); await saving;
    expect(store.state.notice).not.toContain("已完整校验并保存");
    expect(store.state.botFileSave).toBe(null);
  } finally { store.dispose(); }
});

test("Bot-file disposal explicitly cancels while a lost reply never retries", async () => {
  const client = new FakeClient(); const target = botFile(); client.extras = [fileRow(target)];
  const pending = deferred<JsonObject>(); client.botFileSaveReply = () => pending.promise;
  const store = new LibraryStore(client, () => {});
  await settle(); const saving = store.saveBotFile(target); store.dispose();
  expect(client.botFileSaveCancels.length).toBe(1);
  pending.reject(new Error("lost receipt")); await saving;
  expect(client.botFileSaves.length).toBe(1); expect(store.state.error).toBe(null);
});

test("Bot-file save refuses attachments, stale rows, oversize and invalid names", async () => {
  const client = new FakeClient(); const target = botFile(); client.extras = [fileRow(target)];
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); await store.saveBotFile(attachment()); await store.saveBotFile({ ...target, sha256: "b".repeat(64) });
    expect(client.botFileSaves.length).toBe(0);
    expect(canSaveBotFile({ ...target, size: 20 * 1048576 + 1 })).toBe(false);
    expect(canSaveBotFile({ ...target, name: "../file" })).toBe(false);
    expect(canSaveBotFile({ ...target, name: "界".repeat(67) })).toBe(false);
    expect(canSaveBotFile({ ...target, name: "a".repeat(200) })).toBe(true);
    expect(canSaveBotFile(target)).toBe(true);
  } finally { store.dispose(); }
});

test("Artifact opening occurs only on the explicit action and reports OS acceptance", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle();
    expect(client.artifactOpens.length).toBe(0);
    await store.openArtifactInBrowser(); expect(client.artifactOpens.length).toBe(1);
    expect(client.artifactOpens[0].artifact).toEqual(client.current);
    expect(store.state.notice).toContain("不代表浏览器已启动");
  } finally { store.dispose(); }
});

test("Artifact close and reopen cannot consume a previous open receipt", async () => {
  const client = new FakeClient(); const pending = deferred<JsonObject>(); client.artifactOpenReply = () => pending.promise;
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle(); const opening = store.openArtifactInBrowser();
    store.closeArtifact(); store.open(client.current); await settle();
    expect(client.artifactOpenCancels.length).toBe(1);
    pending.resolve({ outcome: "opened", target: { botId: client.current.botId, artifactId: client.current.id, size: client.current.size, sha256: client.current.sha256 } });
    await opening; expect(store.state.notice).not.toContain("系统已接受");
    expect(client.artifactOpens.length).toBe(1);
  } finally { store.dispose(); }
});

test("Artifact stale-version and failed open receipts cannot report opened", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle();
    client.artifactOpenReply = async () => ({ outcome: "opened", target: { botId: client.current.botId, artifactId: client.current.id, size: client.current.size, sha256: artifact("different").sha256 } });
    await store.openArtifactInBrowser(); expect(store.state.error).toContain("目标回执不匹配");
    client.artifactOpenReply = async () => ({ outcome: "failed", error: { code: "systemOpen", message: "No system handler" } });
    await store.openArtifactInBrowser(); expect(store.state.error).toBe("No system handler");
    expect(client.artifactOpens.length).toBe(2);
  } finally { store.dispose(); }
});

import { expect, test } from "nsh/test";
import type { Json, JsonObject, MutationResult } from "../../src/features/contracts";
import { bindLibrarySend, openLibraryArtifact, receiveLibraryEvents } from "../../src/features/library/ports";
import { LibraryStore } from "../../src/features/library/store";
import { BOT, FakeClient, SESSION, artifact, attachment, card, deferred, fileRow, settle } from "./fixtures";

test("a late list from Bot A never replaces Bot B", async () => {
  const client = new FakeClient(); const pending = deferred<Json>(); const old = client.list();
  client.readReply = () => pending.promise;
  const store = new LibraryStore(client, () => {});
  try {
    client.selected = "other_bot"; client.current = artifact(client.html, { botId: "other_bot" }); client.readReply = null;
    store.context(client.selected, true); pending.resolve(old); await settle();
    expect(store.state.botId).toBe("other_bot");
    expect(store.state.loaded).toBe(true);
    expect(store.state.items[0].kind === "artifact" && store.state.items[0].artifact.botId).toBe("other_bot");
    expect(store.state.document).toBe(null);
  } finally { store.dispose(); }
});

test("read failure is explicit and only manual refresh retries it", async () => {
  const client = new FakeClient(); client.readReply = () => { throw new Error("offline fixture"); };
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); expect(store.state.loaded).toBe(false); expect(store.state.error).toContain("offline fixture");
    expect(client.reads.length).toBe(1);
    client.readReply = null; store.refresh(); await settle();
    expect(store.state.loaded).toBe(true); expect(store.state.error).toBe(null);
  } finally { store.dispose(); }
});

test("an old chat card opens current Library content and its newest reply entry", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); expect(openLibraryArtifact(client, card())).toBe(true); await settle();
    expect(store.state.selected?.entryId).toBe("card_current");
    expect(store.state.document?.artifact.rev).toBe(1);
    expect(store.state.title).toBe("Library report");
    expect(openLibraryArtifact(client, card({ botId: "another_bot" }))).toBe(false);
  } finally { store.dispose(); }
});

test("Artifact save uses the selected exact metadata and reports only a saved receipt", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle();
    await store.saveArtifact();
    expect(client.artifactSaves.length).toBe(1);
    expect(client.artifactSaves[0].artifact).toEqual(client.current);
    expect(client.artifactSaves[0].requestId).toMatch(/^[0-9a-f-]{36}$/i);
    expect(store.state.notice).toContain("Library report.html");
    expect(store.state.error).toBe(null);
  } finally { store.dispose(); }
});

test("closing an Artifact requests cancellation and a late save receipt cannot report success", async () => {
  const client = new FakeClient(); const pending = deferred<JsonObject>(); const store = new LibraryStore(client, () => {});
  client.artifactSaveReply = () => pending.promise;
  try {
    await settle(); store.open(client.current); await settle();
    const saving = store.saveArtifact();
    const requestId = client.artifactSaves[0].requestId;
    store.closeArtifact();
    expect(client.artifactSaveCancels).toEqual([{ requestId, generation: "0" }]);
    pending.resolve({ outcome: "saved", fileName: "Library report.html" });
    await saving;
    expect(store.state.notice).not.toContain("已保存为");
    expect(store.state.selected).toBe(null);
  } finally { store.dispose(); }
});

test("quiet publish and rename refresh current HTML while preserving a dirty title", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle(); store.title("Unsent local title");
    client.html = "<h1>Quiet new document</h1>";
    client.current = artifact(client.html, { title: "Remote title", updatedAt: 3000, rev: 2 });
    const frame = { session: SESSION, through: 1, records: [{ sequence: 1, kind: "artifact", botId: BOT, artifact: client.current }] };
    receiveLibraryEvents(client, frame); await settle();
    expect(store.state.document?.html).toBe(client.html);
    expect(store.state.title).toBe("Unsent local title"); expect(store.state.conflict).toBe(true);
    const reads = client.reads.length; receiveLibraryEvents(client, frame); await settle();
    expect(client.reads.length).toBe(reads);
    client.current = { ...client.current, title: "Remote rename", rev: 3 };
    receiveLibraryEvents(client, { session: SESSION, through: 2, records: [...frame.records, { sequence: 2, kind: "artifact", botId: BOT, artifact: client.current }] }); await settle();
    expect(store.state.selected?.title).toBe("Remote rename");
    expect(store.state.title).toBe("Unsent local title");
  } finally { store.dispose(); }
});

test("Library image uploads use entry-bound metadata independently of loaded messages", async () => {
  const client = new FakeClient(); const target = attachment(); client.extras = [fileRow(target)];
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.preview(target); await settle();
    expect(store.state.image?.target.entryId).toBe(target.entryId);
    expect(client.reads.some(read => read.method === "readUpload")).toBe(true);
    const image = store.state.image!;
    store.decoded(image.url, image.request + 1, 1, 1);
    expect(store.state.image?.decoded).toBe(false);
    store.decoded(image.url, image.request, 1, 1); expect(store.state.image?.decoded).toBe(true);
    store.zoom(100); expect(store.state.image?.zoom).toBe(4);
    store.closeFile(); expect(store.state.image).toBe(null);
  } finally { store.dispose(); }
});

test("acknowledged rename refreshes the list and does not manufacture a draft conflict", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle(); store.title("Saved title");
    await store.rename(); await settle();
    expect(client.mutations.length).toBe(1);
    expect(client.mutations[0].method).toBe("renameArtifact");
    expect(store.state.selected?.title).toBe("Saved title"); expect(store.state.conflict).toBe(false);
  } finally { store.dispose(); }
});

test("Unknown rename remains locked across page remount until explicit current-version acknowledgement", async () => {
  const client = new FakeClient(); client.mutateReply = () => ({ id: "rename_unknown", outcome: "unknown", message: "Uncertain rename" });
  let store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle(); store.title("Possible title");
    await store.rename(); await store.rename(); expect(client.mutations.length).toBe(1);
    store.dispose(); store = new LibraryStore(client, () => {}); await settle(); store.open(client.current); await settle();
    expect(store.renameLock()?.outcome).toBe("unknown");
    client.current = { ...client.current, title: "Possible title", rev: 2 };
    await store.reconcileRename(); await settle();
    expect(store.renameLock()?.outcome).toBe("unknown");
    store.acknowledgeRename(); expect(store.renameLock()).toBe(null);
    expect(client.mutations.length).toBe(1);
  } finally { store.dispose(); }
});

test("artifact composer preserves newer drafts and bounds concurrent Unknown reconciliation", async () => {
  const client = new FakeClient(); const drafts = new Map<string, string>(); const pending = deferred<MutationResult>(); let reconciles = 0;
  const unbind = bindLibrarySend(client, {
    draft: key => drafts.get(key) ?? "", setDraft: (key, text) => { drafts.set(key, text); },
    send: async () => ({ id: "send_receipt", outcome: "unknown", message: "Uncertain send" }),
    reconcile: () => { reconciles++; return pending.promise; },
  });
  const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle(); store.composer("First draft"); await store.send();
    expect(store.sendLock()?.outcome).toBe("unknown"); store.composer("Newer draft");
    const first = store.reconcileSend(); const second = store.reconcileSend(); expect(reconciles).toBe(1);
    pending.resolve({ id: "send_receipt", outcome: "succeeded", message: "Confirmed" }); await first; await second;
    expect(store.sendLock()).toBe(null); expect(store.state.composer).toBe("Newer draft");
    expect(client.mutations.length).toBe(0);
  } finally { store.dispose(); unbind(); }
});

test("missing event records invalidate content and trigger a fresh Library read", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle();
    receiveLibraryEvents(client, { session: SESSION, through: 1, records: [] });
    expect(store.state.document).toBe(null); expect(store.state.loaded).toBe(false);
    await settle(); expect(store.state.loaded).toBe(true);
    expect(client.reads.filter(read => read.method === "library").length).toBe(2);
  } finally { store.dispose(); }
});

test("same-Bot bridge generation changes discard content and retain the title draft", async () => {
  const client = new FakeClient(); const store = new LibraryStore(client, () => {});
  try {
    await settle(); store.open(client.current); await settle(); store.title("Keep this local draft");
    const previousReads = client.reads.length; client.projectReads(); await settle();
    expect(client.reads.length).toBe(previousReads);
    client.generation = "1"; client.html = "<h1>New session content</h1>";
    client.current = artifact(client.html, { title: "New remote title", updatedAt: 4000, rev: 2 });
    client.projectReads();
    expect(store.state.document).toBe(null);
    await settle();
    expect(store.state.document?.html).toBe(client.html);
    expect(store.state.title).toBe("Keep this local draft");
    expect(store.state.conflict).toBe(true);
  } finally { store.dispose(); }
});

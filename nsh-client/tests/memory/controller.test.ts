import { expect, test } from "nsh/test";
import type { Json, MutationResult } from "../../src/features/contracts";
import { MemoryController } from "../../src/features/memory/controller";
import { deferred, file, FixtureClient, memory } from "./fixtures";

function ready() {
  const client = new FixtureClient();
  const model = new MemoryController(client);
  model.observe(model.snapshot());
  return { client, model };
}

test("read payloads use only official memory and memoryFile arguments", async () => {
  const { client, model } = ready();
  await model.refresh();
  await model.openNote(model.view!.files!.bot.files[0], false);
  expect(client.reads).toEqual([
    { method: "memory", body: { botId: "alpha" } },
    { method: "memoryFile", body: { botId: "alpha", shared: false, file: "topic.md" } },
  ]);
  model.chooseVersion(9);
  expect(model.selectedVersion).toBe(9);
  expect(model.detail!.versions[1].content).toBe(null);
  expect(client.mutations.length).toBe(0);
  model.dispose();
});

test("late list response cannot cross a Bot round trip or replace a newer list", async () => {
  const { client, model } = ready();
  const old = deferred<Json>();
  client.reader = () => old.promise;
  const pending = model.refresh();
  client.select("beta"); model.observe(model.snapshot());
  client.select("alpha"); model.observe(model.snapshot());
  client.reader = async () => memory("alpha", 6);
  await model.refresh();
  old.resolve(memory("alpha", 5)); await pending;
  expect(model.view!.memoryRev).toBe(6);
  model.dispose();
});

test("late shared file cannot fill the Bot detail even with the same name", async () => {
  const { client, model } = ready();
  await model.refresh();
  model.chooseSection("shared");
  const old = deferred<Json>();
  client.reader = () => old.promise;
  const pending = model.openNote(model.view!.files!.yours.files[0], true);
  model.chooseSection("bot");
  client.reader = async () => file();
  await model.openNote(model.view!.files!.bot.files[0], false);
  old.resolve(file("alpha", true)); await pending;
  expect(model.selected!.shared).toBe(false);
  expect(model.detail!.content).toBe("current");
  model.dispose();
});

test("higher memoryRev invalidates detail and rejects a regressed list", async () => {
  const { client, model } = ready();
  await model.refresh();
  await model.openNote(model.view!.files!.bot.files[0], false);
  client.config.memoryRev = 6; model.observe(model.snapshot());
  expect(model.detail).toBe(null);
  client.reader = async () => memory("alpha", 5);
  await model.refresh();
  expect(model.view).toBe(null);
  expect(model.error).toContain("修订号");
  model.dispose();
});

test("project entry rereads outside-Harness notes and info resets at selection boundaries", async () => {
  const { client, model } = ready();
  await model.refresh();
  model.showInfo("harness"); model.chooseSection("project");
  expect(model.info).toBe(null);
  expect(client.reads.length).toBe(2);
  model.showInfo("dreams"); client.select("beta"); model.observe(model.snapshot());
  expect(model.info).toBe(null);
  model.dispose();
});

test("bool/null/shared capabilities gate settings without a backend whitelist", () => {
  for (const shared of [true, false]) {
    const { client, model } = ready();
    client.config.harnessMemory = null; client.config.harnessMemoryShared = shared;
    model.observe(model.snapshot());
    expect(model.intent("harnessMemory")).toBe(null);
    expect(model.current.harnessShared).toBe(shared);
    expect(model.intent("sharedMemory")!.target).toBe(false);
    model.dispose();
  }
});

test("fresh Bot, capability, folder, value and online checks reject stale controls", async () => {
  for (const change of ["bot", "capability", "folder", "value", "offline", "deleted", "group"]) {
    const { client, model } = ready();
    const intent = model.intent("harnessMemory")!;
    if (change === "bot") client.select("beta");
    if (change === "capability") client.config.harnessMemory = null;
    if (change === "folder") client.config.cwd = "/other";
    if (change === "value") client.config.harnessMemory = true;
    if (change === "offline") client.connected = false;
    if (change === "deleted") client.config.deleted = true;
    if (change === "group") client.config.kind = "group";
    await model.submit(intent);
    expect(client.mutations.length).toBe(0);
    model.dispose();
  }
});

test("pending mutation blocks duplicate and success never projects an optimistic value", async () => {
  const { client, model } = ready();
  const answer = deferred<MutationResult>(); client.mutator = () => answer.promise;
  const intent = model.intent("harnessMemory")!;
  const pending = model.submit(intent);
  expect(model.intent("harnessMemory")).toBe(null);
  await model.submit(intent);
  expect(client.mutations.length).toBe(1);
  expect(client.mutations[0].body).toEqual({ id: "alpha", harnessMemory: true });
  expect(model.current.harness).toBe(false);
  answer.resolve({ id: "42", outcome: "succeeded", message: "fixture" }); await pending;
  expect(model.current.harness).toBe(false);
  model.dispose();
});

test("Unknown survives navigation and remount, unlock is explicit and sends nothing", async () => {
  const { client, model } = ready();
  client.mutator = async () => ({ id: "42", outcome: "unknown", message: "fixture" });
  await model.submit(model.intent("sharedMemory")!);
  model.dispose();
  const reopened = new MemoryController(client); reopened.observe(reopened.snapshot());
  expect(reopened.intent("sharedMemory")).toBe(null);
  reopened.requestUnlock("sharedMemory");
  client.select("beta"); reopened.observe(reopened.snapshot()); reopened.confirmUnlock();
  client.select("alpha"); reopened.observe(reopened.snapshot());
  expect(reopened.intent("sharedMemory")).toBe(null);
  reopened.requestUnlock("sharedMemory"); reopened.confirmUnlock();
  expect(client.mutations.length).toBe(1);
  expect(reopened.intent("sharedMemory")!.previous).toBe(true);
  reopened.dispose();
});

test("late mutation completion does not overwrite another Bot's notice or notify it", async () => {
  const { client, model } = ready();
  const answer = deferred<MutationResult>(); client.mutator = () => answer.promise;
  const pending = model.submit(model.intent("sharedMemory")!);
  client.select("beta"); model.observe(model.snapshot()); model.notice = "beta notice";
  answer.resolve({ id: "42", outcome: "failed", message: "old alpha failure" }); await pending;
  expect(model.notice).toBe("beta notice");
  expect(client.notifications.length).toBe(0);
  model.dispose();
});

test("known failures allow manual attempts; thrown mutation is Unknown and stays locked", async () => {
  for (const outcome of ["failed", "notSent"] as const) {
    const { client, model } = ready();
    client.mutator = async () => ({ id: "42", outcome, message: "fixture" });
    await model.submit(model.intent("sharedMemory")!);
    expect(model.intent("sharedMemory")!.previous).toBe(true);
    expect(client.mutations.length).toBe(1);
    model.dispose();
  }
  const { client, model } = ready();
  client.mutator = async () => { throw new Error("transport"); };
  await model.submit(model.intent("sharedMemory")!);
  expect(model.attempt("sharedMemory")!.outcome).toBe("unknown");
  expect(client.mutations.length).toBe(1);
  model.dispose();
});

test("disposal discards delayed reads and blocks stale setting intents", async () => {
  const { client, model } = ready();
  const answer = deferred<Json>(); client.reader = () => answer.promise;
  const intent = model.intent("sharedMemory")!;
  const pending = model.refresh(); model.dispose();
  answer.resolve(memory()); await pending; await model.submit(intent);
  expect(model.view).toBe(null);
  expect(client.mutations.length).toBe(0);
});

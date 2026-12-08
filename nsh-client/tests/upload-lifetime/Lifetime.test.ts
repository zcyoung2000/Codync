import { expect, test } from "nsh/test";
import type { SendReceipt } from "../../src/features/chat/contracts";
import { MAX_FILE_BYTES } from "../../src/features/chat/session";
import { createUploadFixture, file, flush } from "./fixture";

test("a refused batch releases its completed stages, preserves prior attachments and frees capacity for an explicit new selection", async () => {
  const { native, store, conversation, session, target } = createUploadFixture();
  try {
    session.edit(target, { text: "Original text" });
    await session.attach(conversation, target, [file("kept.txt")]);
    const original = session.draft(target);
    native.failedName = "refused.txt";
    expect(await session.attach(conversation, target, [file("one.txt"), file("two.txt"), file("refused.txt")])).toBe(false);
    expect(session.draft(target)).toEqual(original);
    expect([...native.stages.keys()]).toEqual([original.files[0].id]);
    expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(2);
    expect(await session.attach(conversation, target, Array.from({ length: 7 }, (_, index) => file(`new-${index}.txt`)))).toBe(true);
    expect(session.draft(target).files.length).toBe(8);
    expect(native.stages.size).toBe(8);
    expect(native.calls.some(call => call.name === "send")).toBe(false);
  } finally { store.close(); }
});

test("removing unused attachments releases only removed stages and repeated add/remove does not exhaust the eight slots", async () => {
  const { native, store, conversation, session, target } = createUploadFixture();
  try {
    await session.attach(conversation, target, [file("kept.txt")]);
    const kept = session.draft(target).files[0];
    for (let index = 0; index < 10; index += 1) {
      expect(await session.attach(conversation, target, [file(`removed-${index}.txt`)])).toBe(true);
      expect(session.editCurrent(conversation, target, { files: [kept] })).toBe(true);
      await flush();
      expect([...native.stages.keys()]).toEqual([kept.id]);
    }
    expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(10);
    expect(native.calls.filter(call => call.name === "dropUpload").every(call => call.body.botId === "owner" && call.body.generation === "1")).toBe(true);
  } finally { store.close(); }
});

test("the whole batch is size-checked before any stage is reserved", async () => {
  const { native, store, conversation, session, target } = createUploadFixture();
  try {
    const oversized = file("oversized.txt");
    Object.defineProperty(oversized, "size", { value: MAX_FILE_BYTES + 1 });
    expect(await session.attach(conversation, target, [file("small.txt"), oversized])).toBe(false);
    expect(native.calls.length).toBe(0);
    expect(session.draft(target).files).toEqual([]);
    expect(session.staging(target)).toBe(false);
  } finally { store.close(); }
});

test("a completed upload that loses its draft revision is released without changing the new text", async () => {
  const { native, store, conversation, session, target } = createUploadFixture();
  try {
    const stageUpload = conversation.stageUpload;
    conversation.stageUpload = async (wanted, picked) => {
      const upload = await stageUpload(wanted, picked);
      session.editCurrent(conversation, wanted, { text: "Edited while uploading" });
      return upload;
    };
    expect(await session.attach(conversation, target, [file("late.txt")])).toBe(false);
    expect(native.stages.size).toBe(0);
    expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(1);
    expect(session.draft(target).text).toBe("Edited while uploading");
    expect(session.draft(target).files).toEqual([]);
  } finally { store.close(); }
});

test("a switched or offline target cannot release an old stage through the new context", async () => {
  for (const transition of ["switch", "offline"]) {
    const { native, store, conversation, session, target } = createUploadFixture();
    try {
      const stageUpload = conversation.stageUpload;
      conversation.stageUpload = async (wanted, picked) => {
        const upload = await stageUpload(wanted, picked);
        if (transition === "switch") { native.botId = "other"; native.generation = "2"; }
        else native.online = false;
        store.tick();
        return upload;
      };
      expect(await session.attach(conversation, target, [file("old-target.txt")])).toBe(false);
      expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(0);
      expect(session.draft(target).files).toEqual([]);
      expect(session.draft(conversation.target()!).files).toEqual([]);
    } finally { store.close(); }
  }
});

test("editing the next draft never drops stages referenced by a pending or Unknown send", async () => {
  const { native, store, conversation, session, target } = createUploadFixture();
  try {
    await session.attach(conversation, target, [file("submitted.txt")]);
    const submitted = session.draft(target).files;
    let finish!: (receipt: SendReceipt) => void;
    conversation.send = () => new Promise(resolve => { finish = resolve; });
    const sending = session.send(conversation, target, true);
    expect(session.sendState(target).pending).toBe(true);
    session.editCurrent(conversation, target, { text: "Next input", files: [] });
    await flush();
    expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(0);
    finish({ id: "original-send", target, outcome: "unknown", message: "Scripted uncertainty" });
    await sending;
    session.editCurrent(conversation, target, { files: submitted });
    session.editCurrent(conversation, target, { files: [] });
    await flush();
    expect(session.sendState(target).unknown).toBe(true);
    expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(0);
    expect(session.draft(target).text).toBe("Next input");
  } finally { store.close(); }
});

test("a refused local release preserves the draft and returns the batch failure without retrying uploads or cleanup", async () => {
  const { native, store, conversation, session, target } = createUploadFixture();
  try {
    session.edit(target, { text: "Keep this input" });
    native.failedName = "refused.txt";
    native.rejectDrop = true;
    expect(await session.attach(conversation, target, [file("completed.txt"), file("refused.txt")])).toBe(false);
    await flush();
    expect(session.draft(target).text).toBe("Keep this input");
    expect(session.draft(target).files).toEqual([]);
    expect(session.staging(target)).toBe(false);
    expect(session.notice(target)).toContain("Scripted stage refusal");
    expect(native.calls.filter(call => call.name === "beginUpload").length).toBe(2);
    expect(native.calls.filter(call => call.name === "dropUpload").length).toBe(1);
    expect(native.stages.size).toBe(1);
  } finally { store.close(); }
});

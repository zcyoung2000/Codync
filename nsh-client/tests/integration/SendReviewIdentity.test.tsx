import { expect, open, test } from "nsh/test";

test("original send review never substitutes the current selection epoch", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Review after epoch change");
  await app.waitFor('text:{"outcome":"unknown","epoch":1,"confirmations":0,"sends":1}');
}, 30_000);

test("restored destination and nonce do not invent an original Session capture", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Restored receipt review");
  await app.waitFor('text:{"outcome":"unknown","confirmations":0,"sends":0,"retained":true}');
}, 30_000);

test("a delayed command receipt can be reviewed without resending", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Review delayed send admission");
  let serialized = "";
  const deadline = Date.now() + 5_000;
  while (!serialized && Date.now() < deadline) {
    serialized = app.texts().find(value => value.startsWith('{"commandId":')) ?? "";
    if (!serialized) await new Promise(resolve => setTimeout(resolve, 50));
  }
  expect(serialized.length > 0).toBe(true);
  const result = JSON.parse(serialized || "{}");
  expect(result).toEqual({ commandId: "1", reviewId: "runtime-1", commandIdOnReceipt: "1", confirmationId: "runtime-1", review: "unknown", again: "unknown", sameRuntimeId: true, original: "unknown", sends: 1 });
}, 30_000);

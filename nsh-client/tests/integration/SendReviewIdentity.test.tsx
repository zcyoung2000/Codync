import { open, test } from "nsh/test";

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

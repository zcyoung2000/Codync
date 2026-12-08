import { expect, open, test } from "nsh/test";

test("File staging crosses the adapter in sequential bounded slices before quoted send", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Upload slices and quote");
  await app.waitFor('text:{"chunks":[{"offset":0,"length":393216},{"offset":393216,"length":3}],"upload":{"id":"fixture-stage","name":"notes.txt","size":393219,"type":"text/plain"},"outcome":"sent","payload":{"botId":"owner","generation":"1","text":"reply","files":["fixture-stage"],"reply":{"id":"entry","author":"owner","text":"canonical fixture text"}}}');
}, 30_000);

test("empty File requires one final zero-byte chunk", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Zero byte file");
  await app.waitFor('text:{"size":0,"chunks":[{"offset":0,"length":0}]}');
}, 30_000);

for (const label of ["Forged upload proof", "Late upload identity"]) test(`${label} never becomes a sendable attachment or retries bytes`, async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press(`label:${label}`);
  await app.waitFor('text:{"rejected":true,"chunks":1,"sends":0}');
  expect(app.texts()).not.toContain("incorrectly-accepted");
}, 30_000);

test("card actions use canonical top-level rev and retain accepted evidence", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Card metadata");
  await app.waitFor('text:{"outcome":"succeeded","evidence":{"kind":"accepted"},"request":{"botId":"owner","entryId":"permission","seq":2,"optionId":"allow"},"rev":null}');
}, 30_000);

test("thread queue actions send owner plus task and exact entry revision", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Thread queue owner");
  await app.waitFor('text:{"outcome":"succeeded","request":{"botId":"owner","taskId":"task","entryId":"queue","seq":3,"expectedRev":17},"talk":true,"talkFiles":false}');
}, 30_000);

test("wrong entry in action receipt is Unknown and remains native-retained", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Forged card receipt");
  await app.waitFor('text:{"outcome":"unknown","retained":1,"commands":1}');
}, 30_000);

test("known native refusal is not Unknown and permits a new explicit send", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Predispatch refusal");
  await app.waitFor('text:{"first":"notSent","second":"sent","sends":2}');
}, 30_000);

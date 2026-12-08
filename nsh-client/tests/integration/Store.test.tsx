import { expect, open, test } from "nsh/test";

test("global read works without a selected Bot and never injects a Bot", async () => {
  const app = await open("./StoreFixture.tsx");
  await app.press("label:Global read");
  await app.waitFor('text:global:{"generation":"1"}');
}, 30_000);

test("same-session read with a different echoed request is rejected", async () => {
  const app = await open("./StoreFixture.tsx");
  await app.press("label:Forged envelope");
  await app.waitFor("text:forged-rejected");
  expect(app.texts()).not.toContain("incorrectly-accepted");
}, 30_000);

test("Unknown mutation is retained across action types with no acknowledgement or resend", async () => {
  const app = await open("./StoreFixture.tsx");
  await app.press("label:Unknown mutation");
  await app.waitFor('text:{"first":"unknown","second":"unknown","sameId":true,"actions":1,"acks":[],"retained":1}');
}, 30_000);

test("receipt wait times out independently while poll remains busy", async () => {
  const app = await open("./StoreFixture.tsx");
  await app.press("label:Busy poll timeout");
  await app.waitFor("text:independent-timeout");
}, 30_000);

test("connection recovery can clear a transient poll fault", async () => {
  const app = await open("./StoreFixture.tsx");
  await app.press("label:Recover connection");
  await app.waitFor("text:recovered");
  expect(app.texts()).not.toContain("recovery-failed");
}, 30_000);

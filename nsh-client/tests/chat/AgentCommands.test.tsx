import { expect, open, test } from "nsh/test";

test("main-chat slash menu filters exact projected commands and strips unknown keys", async () => {
  const app = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await app.press("label:Fixture Agent commands");
  await app.type("id:chat-input", "/rev");
  await app.waitFor("id:chat-slash-option-0");
  expect(app.texts()).toContain("/review");
  expect(app.texts()).toContain("Review these changes");
  expect(app.texts()).not.toContain("must not display");
  await app.press("id:chat-slash-option-0");
  expect(app.value("id:chat-input")).toBe("/review ");
  expect(app.texts().join("\n")).not.toContain('"operation":"send"');
}, 30_000);

test("enabled locally installed skills appear by ID or display name and insert their contract ID", async () => {
  const app = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await app.type("id:chat-input", "/PDF");
  await app.waitFor("id:chat-slash-option-0");
  expect(app.texts()).toContain("/pdf");
  expect(app.texts()).toContain("Read PDF documents");
  expect(app.texts()).not.toContain("/unused");
  await app.press("id:chat-slash-option-0");
  expect(app.value("id:chat-input")).toBe("/pdf ");
}, 30_000);

test("legacy missing command list stays empty and a group aggregates member skills, never Agent commands", async () => {
  const legacy = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await legacy.type("id:chat-input", "/rev");
  expect(legacy.shows("id:chat-slash-suggestions")).toBe(false);

  const group = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await group.press("label:Fixture Agent commands");
  await group.press("label:Fixture 群聊");
  await group.type("id:chat-input", "/rev");
  expect(group.shows("id:chat-slash-suggestions")).toBe(false);
  await group.clear("id:chat-input");
  await group.type("id:chat-input", "/pdf");
  await group.waitFor("id:chat-slash-option-0");
  expect(group.texts()).toContain("/pdf");
  await group.press("id:chat-slash-option-0");
  expect(group.value("id:chat-input")).toBe("/pdf ");
}, 30_000);

test("an invalid list is not partially consumed and a thread can use its selected Agent commands", async () => {
  const invalid = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await invalid.press("label:Fixture invalid Agent commands");
  await invalid.type("id:chat-input", "/valid");
  expect(invalid.shows("id:chat-slash-suggestions")).toBe(false);

  const thread = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await thread.press("label:Fixture Agent commands");
  await thread.press("label:Fixture 线程一");
  await thread.type("id:chat-input", "/rev");
  expect(thread.shows("id:chat-slash-suggestions")).toBe(true);
  await thread.press("id:chat-slash-option-0");
  expect(thread.value("id:chat-input")).toBe("/review ");
}, 30_000);

test("Return selects a partial command but sends an exact command as typed", async () => {
  const app = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await app.press("label:Fixture Agent commands");
  await app.type("id:chat-input", "/rev");
  await app.keyboard.press("enter");
  expect(app.value("id:chat-input")).toBe("/review ");
  expect(app.texts().join("\n")).not.toContain('"operation":"send"');

  await app.clear("id:chat-input");
  await app.type("id:chat-input", "/review");
  await app.submit("id:chat-input");
  expect(app.texts().join("\n")).toContain('"text":"/review"');
}, 30_000);

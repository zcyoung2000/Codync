import { expect, open, test } from "nsh/test";
import { threadPrompt } from "../../src/features/chat/model";

test("conversation adapter validates the quoted entry and submits through exact startThread schema", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Create thread from exact entry");
  await app.waitFor("id:prepared-result");
  const result = JSON.parse(app.texts().find(text => text.startsWith('{"outcome":"succeeded"')) ?? "{}");
  expect(result.method).toBe("startThread");
  expect(result.body).toEqual({ botId: "owner", text: threadPrompt("entry", "canonical fixture text", "Summarize facts"), generation: "1" });
}, 30_000);

test("changed entry revision is refused before a startThread command is dispatched", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Changed quote refuses thread");
  await app.waitFor('text:{"outcome":"notSent","startThreadCalls":0}');
}, 30_000);

test("nonfinal agent output is refused as thread context", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Nonfinal source refuses thread");
  await app.waitFor('text:{"outcome":"notSent","startThreadCalls":0}');
}, 30_000);

test("oversized task text is refused instead of silently truncated", async () => {
  const app = await open("./PreparedChatFixture.tsx");
  await app.press("label:Oversized instruction refuses thread");
  await app.waitFor('text:{"outcome":"notSent","startThreadCalls":0}');
}, 30_000);

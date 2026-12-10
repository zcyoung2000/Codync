import { expect, open, test } from "nsh/test";

test("handoff and agent-switch notices disclose only their carried text on explicit expansion", async () => {
  const app = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await app.press("label:Fixture Handoff");
  expect(app.texts()).toContain("上下文已转交");
  expect(app.texts()).not.toContain("Carry the investigation notes and open questions.");
  expect(app.texts().join("\n")).not.toContain('"operation":"send"');
  await app.press("id:chat-transfer-toggle:handoff-notice");
  expect(app.texts()).toContain("Carry the investigation notes and open questions.");

  await app.press("label:Fixture Agent switch");
  expect(app.texts()).toContain("上下文已交接");
  expect(app.texts()).toContain("Claude Work → Codex");
  expect(app.texts()).not.toContain("Continue from the verified state.");
  await app.press("id:chat-transfer-toggle:switch-notice");
  expect(app.texts()).toContain("Continue from the verified state.");
  expect(app.texts().join("\n")).not.toContain('"operation":"send"');
}, 30_000);

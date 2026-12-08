import { open, test } from "nsh/test";

test("static native document loads and refuses the fixed test script evaluation", async () => {
  const app = await open("./Static.tsx", { width: 1000, height: 850, colorScheme: "light" });
  await app.waitFor("text:Static container loaded", { timeout: 30_000 });
  await app.screenshot("../.nsh/validation-tsx/artifact-static.png");
  await app.press("id:inspect-static");
  await app.waitFor('text:{"error":"Fixture evaluation failed","nativeBlockedFrames":0}', { timeout: 30_000 });
}, 60_000);

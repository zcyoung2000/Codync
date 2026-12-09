import { open, test } from "nsh/test";

test("static native document loads and refuses the fixed test script evaluation", async () => {
  const app = await open("./Static.tsx", { width: 1000, height: 850, colorScheme: "light" });
  await app.waitFor("text:Static container loaded", { timeout: 30_000 });
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/validation-tsx/artifact-static.png");
  await app.press("id:inspect-static");
  await app.waitFor('text:{"error":"Fixture evaluation failed","nativeBlockedFrames":0}', { timeout: 30_000 });
}, 60_000);

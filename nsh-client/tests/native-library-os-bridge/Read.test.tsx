import { expect, open, test } from "nsh/test";

test("real Session reads only canonical loopback artifact, multi-chunk Bot file and empty file", async () => {
  const app = await open("./App.tsx", { width: 1100, height: 800 });
  await app.waitFor("text:IDLE; connect only to the fixture launcher");
  await app.press("id:connect");
  await app.waitFor("text:READY CODYNC-OS-FIXTURE-v1", { timeout: 30_000 });
  await app.press("id:read");
  await app.waitFor("text:READS VERIFIED artifact + multichunk file + empty file", { timeout: 30_000 });
  expect(app.texts()).not.toContain("RECEIPT");
  await app.press("id:close");
  await app.waitFor("text:Session closed; outstanding receipt may be lost. No automatic retry.");
}, 90_000);

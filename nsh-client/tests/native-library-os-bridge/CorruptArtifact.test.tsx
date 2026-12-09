import { open, test } from "nsh/test";

test("real Session refuses changed artifact bytes before any picker or OS open", async () => {
  const app = await open("./App.tsx", { width: 1100, height: 800 });
  await app.press("id:connect");
  await app.waitFor("text:READY CODYNC-OS-FIXTURE-v1", { timeout: 30_000 });
  await app.press("id:read");
  await app.waitFor("text:ERROR Error: Read failed or changed context: readArtifact", { timeout: 30_000 });
  await app.press("id:close");
}, 90_000);

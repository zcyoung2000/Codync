import { open, test } from "nsh/test";

test("fixture reader refuses full Bot file SHA mismatch without invoking a save", async () => {
  const app = await open("./App.tsx", { width: 1100, height: 800 });
  await app.press("id:connect");
  await app.waitFor("text:READY CODYNC-OS-FIXTURE-v1", { timeout: 30_000 });
  await app.press("id:read");
  await app.waitFor("text:ERROR Error: File whole SHA mismatch", { timeout: 30_000 });
  await app.press("id:close");
}, 90_000);

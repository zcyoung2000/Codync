import { expect, open, test } from "nsh/test";

test("QuickJS TSX invokes the real Rust integrity module", async () => {
  const app = await open("./BridgeFixture.tsx", { width: 1200, height: 800 });
  expect(app.texts()).toContain("codync-native/1");
  await app.press("label:验证原生模块");
  expect(app.texts()).toContain("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}, 30_000);

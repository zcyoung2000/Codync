import { expect, open, test } from "nsh/test";

test("real isolated WebKit runs local scripts with no parent, native bridge, storage or external resources", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 850 });
  await app.waitFor("text:隔离本地 fixture · macOS · loaded", { timeout: 30_000 });
  await app.press("id:inspect-artifact");
  await app.waitUntil(() => app.texts().some(text => text.includes('"fetchBlocked":true') && text.includes('"scriptBlocked":true')), { timeout: 30_000 });
  const report = app.texts().find(text => text.startsWith('{"count":')) ?? "{}";
  const value = JSON.parse(report);
  expect(value.parentBlocked).toBe(true);
  expect(value.nativeAbsent).toBe(true);
  expect(value.storageBlocked).toBe(true);
  expect(value.fetchBlocked).toBe(true);
  expect(value.socketBlocked).toBe(true);
  expect(value.popupBlocked).toBe(true);
  expect(value.imageBlocked).toBe(true);
  expect(value.fileBlocked).toBe(true);
  expect(value.scriptBlocked).toBe(true);
  expect(value.violations).toContain("connect-src");
  expect(value.violations).toContain("img-src");
  expect(value.nativeBlockedFrames > 0 || value.violations.includes("frame-src")).toBe(true);
  await app.press("id:increment-artifact");
  await app.waitUntil(() => app.texts().some(text => text.startsWith('{"count":1,')), { timeout: 30_000 });
  await app.screenshot("../../../.nsh/validation-tsx/artifact-interactive.png");
}, 90_000);

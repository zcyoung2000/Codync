import { expect, open, test } from "nsh/test";

test("positive control inserts and loads a nested page from the loopback observation receiver", async () => {
  const app = await open("./Control.tsx", { width: 1000, height: 850 });
  await app.waitFor("text:positive control loaded", { timeout: 30_000 });
  await app.press("id:inspect-control");
  await app.waitFor('text:{"inserted":true,"loaded":"Fixture request received"}', { timeout: 30_000 });
}, 60_000);

test("restricted document inserts the observed nested navigation and still runs its local button", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 850 });
  await app.waitFor("text:隔离本地 fixture · macOS · loaded", { timeout: 30_000 });
  await app.press("id:inspect-artifact");
  const report = JSON.parse(app.texts().find(text => text.startsWith('{"count":')) ?? "{}");
  expect(report.frameInserted).toBe(true);
  expect(report.frameSource).toBe("http://127.0.0.1:18761/negative-nested-case-20261207");
  expect(report.nativeAbsent).toBe(true);
  expect(report.parentBlocked).toBe(true);
  await app.press("id:increment-artifact");
  await app.waitUntil(() => app.texts().some(text => text.startsWith('{"count":1,')), { timeout: 30_000 });
  await app.screenshot("../../../.nsh/validation-tsx/artifact-interactive.png");
}, 60_000);

import { expect, open, test } from "nsh/test";

test("unrelated native polls preserve the loaded archive pages and cursor", async () => {
  const app = await open("./ArchiveFixture.tsx");
  await app.waitFor('text:{"rows":["1-first"],"calls":[{}],"loading":false,"more":true,"error":""}');
  await app.press("label:Load older");
  await app.waitFor('text:{"rows":["1-first","1-100"],"calls":[{},{"before":100}],"loading":false,"more":false,"error":""}');
  await app.press("label:Unrelated poll");
  expect(app.texts()).toContain('{"rows":["1-first","1-100"],"calls":[{},{"before":100}],"loading":false,"more":false,"error":""}');
}, 30_000);

test("a late page from the old generation cannot enter the new archive", async () => {
  const app = await open("./ArchiveFixture.tsx");
  await app.waitFor('text:{"rows":["1-first"],"calls":[{}],"loading":false,"more":true,"error":""}');
  await app.press("label:Hold next read");
  await app.press("label:Change generation");
  await app.waitFor('text:{"rows":["2-first"],"calls":[{},{"before":100},{}],"loading":false,"more":true,"error":""}');
  await app.press("label:Release held read");
  expect(app.texts()).toContain('{"rows":["2-first"],"calls":[{},{"before":100},{}],"loading":false,"more":true,"error":""}');
}, 30_000);

test("read failure is retained through polls until explicit refresh", async () => {
  const app = await open("./ArchiveFixture.tsx");
  await app.waitFor('text:{"rows":["1-first"],"calls":[{}],"loading":false,"more":true,"error":""}');
  await app.press("label:Fail refresh");
  await app.waitFor('text:{"rows":[],"calls":[{},{}],"loading":false,"more":false,"error":"Error: fixture archive offline"}');
  await app.press("label:Unrelated poll");
  expect(app.texts()).toContain('{"rows":[],"calls":[{},{}],"loading":false,"more":false,"error":"Error: fixture archive offline"}');
  await app.press("label:Retry refresh");
  await app.waitFor('text:{"rows":["1-first"],"calls":[{},{},{}],"loading":false,"more":true,"error":""}');
}, 30_000);

test("disconnect invalidates pending pages without loading again", async () => {
  const app = await open("./ArchiveFixture.tsx");
  await app.waitFor('text:{"rows":["1-first"],"calls":[{}],"loading":false,"more":true,"error":""}');
  await app.press("label:Hold next read");
  await app.press("label:Disconnect");
  await app.waitFor('text:{"rows":[],"calls":[{},{"before":100}],"loading":false,"more":true,"error":""}');
  await app.press("label:Release held read");
  expect(app.texts()).toContain('{"rows":[],"calls":[{},{"before":100}],"loading":false,"more":true,"error":""}');
}, 30_000);

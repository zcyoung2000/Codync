import { expect, open, test } from "nsh/test";

test("thread transcript folds only its first Host brief and quotes later Host instructions", async () => {
  const app = await open("./ChatFixture.tsx", { width: 900, height: 800 });
  await app.press("label:Fixture 线程一");
  expect(app.texts().join("\n")).toContain("后续 Host 补充说明以引用样式显示。");
  expect(app.texts().join("\n")).not.toContain("线程启动时由 Host 提供的初始任务说明。");
  await app.press("id:thread-initial-brief:thread-host-brief");
  expect(app.texts().join("\n")).toContain("线程启动时由 Host 提供的初始任务说明。");
  await app.press("id:thread-initial-brief:thread-host-brief");
  expect(app.texts().join("\n")).not.toContain("线程启动时由 Host 提供的初始任务说明。");
}, 30_000);

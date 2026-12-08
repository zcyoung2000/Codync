import { expect, open, test } from "nsh/test";

test("work-thread history states the older-page boundary while main-chat paging remains available", async () => {
  const app = await open("./App.tsx");
  await app.press("label:Fixture 线程一");
  await app.waitFor("id:chat-thread-history-limit", { timeout: 30_000 });
  expect(app.texts()).toContain("工作线程的更早历史分页尚未接入；此处仅显示 Host 当前提供的已载入记录。");
  expect(app.count("id:chat-load-older")).toBe(0);
  expect(app.enabled("id:chat-refresh")).toBe(false);
  expect(app.texts()).toContain("当前线程不能直接重新读取；可切回主聊天后重新打开此线程。");
  await app.screenshot("/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-history-boundary.png");
  await app.press("label:Fixture Bot A");
  expect(app.count("id:chat-thread-history-limit")).toBe(0);
  expect(app.count("id:chat-load-older")).toBe(1);
  expect(app.enabled("id:chat-refresh")).toBe(true);
}, 30_000);

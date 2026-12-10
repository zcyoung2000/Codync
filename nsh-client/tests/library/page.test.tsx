import { expect, open, test } from "nsh/test";

test("Library categories, current-card opening and quiet update preserve title input", async () => {
  const app = await open("./LibraryFixture.tsx", { width: 1000, height: 800 });
  await app.waitFor("text:Library report", { timeout: 30000 });
  expect(app.texts()).toContain("photo.png");
  await app.press("用户附件"); expect(app.texts()).not.toContain("Library report");
  await app.press("全部"); await app.press("Fixture old card");
  await app.waitFor("id:library-title", { timeout: 30000 });
  await app.clear("id:library-title"); await app.type("id:library-title", "Local unsaved title");
  await app.press("源码"); await app.press("Fixture quiet update");
  await app.waitFor("text:远端标题已变化；本地草稿仍保留，请核对后保存。", { timeout: 30000 });
  expect(app.accessibility("id:library-title")?.value).toBe("Local unsaved title");
  await app.press("源码");
  await app.waitUntil(() => app.texts().some(text => text.includes("Quiet report update")), { timeout: 30000 });
  await app.press("返回 Library"); await app.waitFor("text:Quiet remote title", { timeout: 30000 });
  await app.press("Fixture disconnect");
  await app.waitFor("text:连接 Host 并选择一个 Bot 后，可查看这个聊天的产物与文件。", { timeout: 30000 });
}, 60000);

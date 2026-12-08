import { open, test } from "nsh/test";

test("capture rendered ChatPage at normal and narrow widths in both appearances", async () => {
  const app = await open("../chat/ChatFixture.tsx", { width: 1100, height: 850, colorScheme: "light" });
  await app.waitFor("text:最后一条可引用消息");
  await app.type("id:chat-input", "已有草稿\n第二行需要自然换行，发送和听写按钮仍须可见。");
  await app.screenshot("../.nsh/validation-tsx/chat-light.png");
  await app.setViewport(800, 700);
  await app.setColorScheme("dark");
  await app.screenshot("../.nsh/validation-tsx/chat-dark-narrow.png");
}, 60_000);

test("capture rendered Memory and its real file reading panel", async () => {
  const app = await open("../memory/MemoryFixture.tsx", { width: 1100, height: 850, colorScheme: "light" });
  await app.waitFor("text:Memory");
  await app.screenshot("../.nsh/validation-tsx/memory-light.png");
  await app.press("text:查看笔记 topic.md");
  await app.waitFor("text:current", { timeout: 30_000 });
  await app.screenshot("../.nsh/validation-tsx/memory-file-light.png");
  await app.setViewport(800, 700);
  await app.setColorScheme("dark");
  await app.screenshot("../.nsh/validation-tsx/memory-dark-narrow.png");
}, 60_000);

test("capture Library listing and the real restricted HTML container", async () => {
  const app = await open("../library/LibraryFixture.tsx", { width: 1100, height: 850, colorScheme: "light" });
  await app.waitFor("text:Library report");
  await app.screenshot("../.nsh/validation-tsx/library-list-light.png");
  await app.press("label:Fixture old card");
  await app.waitFor("id:library-title");
  await app.waitFor("id:library-safe-html");
  await app.waitFor("text:网页已载入", { timeout: 30_000 });
  await app.screenshot("../.nsh/validation-tsx/library-html-light.png");
  await app.press("text:交互网页（离线）");
  await app.waitFor("text:交互网页已载入", { timeout: 30_000 });
  await app.screenshot("../.nsh/validation-tsx/library-interactive-light.png");
  await app.setViewport(800, 700);
  await app.setColorScheme("dark");
  await app.screenshot("../.nsh/validation-tsx/library-html-dark-narrow.png");
}, 60_000);

test("capture populated domain and remote fixture pages", async () => {
  const domains = await open("../domains/DomainFixture.tsx", { width: 1200, height: 850, colorScheme: "light" });
  await domains.press("label:展示 workflows");
  await domains.waitFor("label:Review");
  await domains.press("label:Review");
  await domains.screenshot("../.nsh/validation-tsx/workflow-light.png");
  await domains.press("label:展示 usage");
  await domains.waitFor("text:Work");
  await domains.screenshot("../.nsh/validation-tsx/usage-light.png");
  const remote = await open("../remote/RemoteFixture.tsx", { width: 1100, height: 850, colorScheme: "light" });
  await remote.waitFor("text:fixture@example.invalid");
  await remote.screenshot("../.nsh/validation-tsx/remote-account-light.png");
  await remote.press("role:tab[SSH]");
  await remote.waitFor("text:SHA256:fixture-fingerprint");
  await remote.setColorScheme("dark");
  await remote.setViewport(800, 700);
  await remote.screenshot("../.nsh/validation-tsx/remote-ssh-dark-narrow.png");
}, 90_000);

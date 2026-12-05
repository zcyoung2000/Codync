import { expect, open, test } from "nsh/test";
test("remote conversation is reachable and refuses disconnected sends",async()=>{
  const app=await open(".",{platform:"macos",width:1200,height:800});
  await app.press("电脑与连接菜单");await app.chooseMenuItem("Cloud / Relay");
  await app.waitUntil(()=>app.texts().includes("打开远程对话"),{timeout:5000});
  await app.waitUntil(()=>app.texts().some(t=>t.includes("缺少 Host Token")),{timeout:10000});
  // Native NSMenu dismissal finishes after the route content is already available.
  await app.wait(350);
  await app.press("打开远程对话");
  await app.waitUntil(()=>app.texts().includes("未连接；请先在 Cloud / Relay 选择电脑"),{timeout:5000});
  expect(app.texts()).toContain("未连接；请先在 Cloud / Relay 选择电脑");
  expect(app.shows("label:远程引用选段")).toBe(false);
  expect(app.shows("label:远程模型 ID")).toBe(false);
  expect(app.shows("label:远程 Thinking 选项 JSON")).toBe(false);
  await app.type("label:远程消息输入","OFFLINE_MUST_NOT_SEND");
  expect(app.enabled("label:发送远程消息")).toBe(false);
  expect(app.value("label:远程消息输入")).toBe("OFFLINE_MUST_NOT_SEND");
  expect(app.texts()).not.toContain("远程 Host 已接受消息；等待事件确认");
},30000);

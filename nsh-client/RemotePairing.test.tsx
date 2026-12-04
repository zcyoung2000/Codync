// Real isolated Host + generated in-memory protocol peer, NOT an iPhone or Clerk login.
import { expect, open, test } from "nsh/test";
test("isolated pending device is discovered and explicitly approved", async () => {
  const app=await open(".",{platform:"macos",width:1200,height:800});
  let dialogs=0;
  app.onDialog(dialog=>{dialogs++;console.log("PAIRING_DIALOG_BUTTONS "+JSON.stringify(dialog.buttons));return dialog.buttons.includes("确认")?"确认":null;});
  await app.waitUntil(()=>app.texts().some(t=>t.includes("默认模型")),{timeout:15000});
  await app.press("电脑与连接菜单");
  await app.chooseMenuItem("手机配对");
  await app.waitUntil(()=>app.texts().includes("已刷新本机 Host 状态。"),{timeout:15000});
  expect(app.texts().some(t=>t.includes("NSH protocol peer"))).toBe(false);
  console.log("PAIRING_PAGE_READY");
  await app.waitUntil(()=>app.texts().some(t=>t.includes("NSH protocol peer")),{timeout:15000});
  await app.press("label:仅授权手机，不加入账户");
  await app.waitUntil(()=>dialogs>0,{timeout:3000});
  await app.waitUntil(()=>!app.shows("label:仅授权手机，不加入账户"),{timeout:15000});
  expect(app.texts().some(t=>t.includes("NSH protocol peer"))).toBe(true);
  // No QR/capability was generated in this renderer; only the authorized peer name is shown.
  await app.screenshot(".nsh/visual/remote-pairing-protocol-approved.png");
},40000);

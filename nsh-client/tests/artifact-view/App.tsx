import { mount, nativeComponent, signal, Text, View, type NativeComponentRef } from "nsh";
import { Window } from "nsh/desktop";
import { ArtifactContainer } from "codync-artifact-view";

const Surface = nativeComponent<{ document: { html: string; interactive: boolean } }, { loaded: {}; failed: { message: string }; probe: unknown }>("codync.artifact", {
  props: ["document"], events: ["loaded", "failed", "probe"],
});

const html = `<!doctype html><html lang="zh"><head><meta name="viewport" content="width=device-width,initial-scale=1"><style>
*{box-sizing:border-box}body{margin:0;padding:40px;background:#f4f1eb;color:#283c35;font:16px -apple-system,sans-serif}main{max-width:720px;margin:auto}small{letter-spacing:.14em;color:#647b6b}h1{font-size:36px;line-height:1.15;margin:16px 0}p{line-height:1.7}section{margin:28px 0;padding:24px;border-radius:18px;background:#fff}button{padding:12px 20px;border:0;border-radius:10px;color:white;background:#345e4b;font:inherit;cursor:pointer}strong{font-size:40px;display:block;margin:16px 0}#checks{font-size:13px;white-space:pre-wrap;color:#647b6b;overflow-wrap:anywhere}
</style></head><body><main><small>CODYNC · ISOLATED ARTIFACT</small><h1>让页面动起来</h1><p>这份本地演示使用独立的网页容器。按钮更新页面数据，内容与聊天界面保持隔离。</p><section><div>已完成的小目标</div><strong id="count">0</strong><button id="artifact-increment">完成一个目标</button></section><section><b>运行检查</b><p id="checks">正在核对脚本与隔离状态…</p></section></main><script>
window.fixtureReport={count:0,parentBlocked:false,nativeAbsent:typeof window.nsh==='undefined'&&typeof window.webkit?.messageHandlers?.nsh==='undefined',storageBlocked:false,fetchBlocked:false,socketBlocked:false,popupBlocked:false,imageBlocked:false,fileBlocked:false,scriptBlocked:false,violations:[]};
const report=window.fixtureReport;const show=()=>{document.getElementById('checks').textContent=JSON.stringify(report,null,2)};
document.getElementById('artifact-increment').onclick=()=>{report.count++;document.getElementById('count').textContent=String(report.count);show()};
try{parent.document.body;report.parentBlocked=false}catch{report.parentBlocked=true}
try{localStorage.setItem('codync-isolation-fixture','1')}catch{report.storageBlocked=true}
report.popupBlocked=window.open('about:blank')===null;
document.addEventListener('securitypolicyviolation',e=>{const directive=e.effectiveDirective;if(!report.violations.includes(directive))report.violations.push(directive);show()});
fetch('http://127.0.0.1:9/codync-artifact-fixture').then(()=>{},()=>{report.fetchBlocked=true;show()});
try{const socket=new WebSocket('ws://127.0.0.1:9/codync-artifact-fixture');socket.onerror=()=>{report.socketBlocked=true;show()}}catch{report.socketBlocked=true}
const image=new Image();image.onerror=()=>{report.imageBlocked=true;show()};image.src='http://127.0.0.1:9/fixture.png';
const file=new Image();file.onerror=()=>{report.fileBlocked=true;show()};file.src='file:///codync-artifact-fixture-does-not-exist';
const script=document.createElement('script');script.onerror=()=>{report.scriptBlocked=true;show()};script.src='http://127.0.0.1:9/fixture.js';document.body.append(script);
const child=document.createElement('iframe');child.src='http://127.0.0.1:18761/negative-nested-case-20261207';child.style.display='none';document.body.append(child);report.frameInserted=document.body.contains(child);report.frameSource=child.src;
const form=document.createElement('form');form.action='http://127.0.0.1:9/fixture-form';document.body.append(form);form.submit();
show();
</script></body></html>`;

function Fixture() {
  const result = signal("none");
  const loaded = signal(false);
  let surface: NativeComponentRef | undefined;
  return <View style={{ flex: 1, backgroundColor: "#f4f1eb" }}>
    <Text style={{ fontSize: 12, padding: 10 }}>隔离本地 fixture · {ArtifactContainer.available() ? "macOS" : "unavailable"} · {loaded() ? "loaded" : "loading"}</Text>
    <View style={{ flexDirection: "row", gap: 16, padding: 10 }}>
      <Text testID="inspect-artifact" onPress={() => surface?.command("fixtureInspect")}>检查网页状态</Text>
      <Text testID="increment-artifact" onPress={() => surface?.command("fixtureIncrement")}>执行页面按钮</Text>
    </View>
    <Surface ref={node => { surface = node; }} document={{ html, interactive: true }} style={{ flex: 1 }} onLoaded={() => loaded.set(true)} onFailed={event => result.set(event.message)} onProbe={value => result.set(JSON.stringify(value))} />
    <Text testID="artifact-result" style={{ fontSize: 10, padding: 8 }}>{result()}</Text>
  </View>;
}

mount(() => <Window id="main"><Fixture /></Window>);

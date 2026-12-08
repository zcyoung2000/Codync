import { mount, nativeComponent, signal, Text, View, type NativeComponentRef } from "nsh";
import { Window } from "nsh/desktop";

const Surface = nativeComponent<{ document: { html: string; interactive: boolean; height: number } }, { loaded: {}; failed: { message: string }; probe: unknown }>("codync.artifact", {
  props: ["document"], events: ["loaded", "failed", "probe"],
});

const html = `<!doctype html><html lang="zh"><head><meta charset="utf-8"><style>
body{margin:0;padding:32px;background:#fff;color:#222;font:16px -apple-system,sans-serif}main{max-width:720px;margin:auto}h1{font-size:30px}p{line-height:1.7}#static-status{padding:20px;border:1px solid #ddd;border-radius:12px}
</style></head><body><main><h1>静态预览</h1><p>这是实际 HTML 文档的正文。字体、颜色和留白来自文档自身的样式。</p><p id="static-status">脚本未执行</p><script>window.fixtureRan=true;document.getElementById('static-status').textContent='SCRIPT EXECUTED';</script></main></body></html>`;

function StaticFixture() {
  const loaded = signal(false);
  const result = signal("");
  let surface: NativeComponentRef | undefined;
  return <View class="flex-1 gap-3 bg-background p-4">
    <Text class="text-sm text-foreground">{loaded() ? "Static container loaded" : "Static container loading"}</Text>
    <Text testID="inspect-static" class="text-sm text-foreground" onPress={() => surface?.command("fixtureStaticInspect")}>Inspect static document</Text>
    <Surface document={{ html, interactive: false, height: 2400 }} ref={node => { surface = node; }} class="flex-1"
      onLoaded={() => loaded.set(true)} onFailed={event => result.set(event.message)} onProbe={value => result.set(JSON.stringify(value))} />
    <Text class="text-sm text-foreground">{result()}</Text>
  </View>;
}

mount(() => <Window id="main"><StaticFixture /></Window>);

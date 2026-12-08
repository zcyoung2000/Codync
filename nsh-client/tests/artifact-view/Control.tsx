import { mount, signal, Text, View, WebView, type WebViewRef } from "nsh";
import { Window } from "nsh/desktop";

function Control() {
  const loaded = signal(false);
  const result = signal("");
  let page: WebViewRef | undefined;
  return <View style={{ flex: 1 }}>
    <Text>{loaded() ? "positive control loaded" : "loading control"}</Text>
    <Text testID="inspect-control" onPress={() => { void page?.evaluate("JSON.stringify({inserted:!!document.getElementById('control-frame'),loaded:document.getElementById('control-frame')?.contentDocument?.title})").then(value => result.set(String(value.value))); }}>检查对照页面</Text>
    <WebView ref={value => { page = value; }} src="http://127.0.0.1:18761/control" incognito style={{ flex: 1 }} onLoad={() => loaded.set(true)} />
    <Text>{result()}</Text>
  </View>;
}

mount(() => <Window id="main"><Control /></Window>);

import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createStore } from "../../src/app/store";
import { createPreferences } from "../../src/app/preferences";
import { MainWindow } from "../../src/app/MainWindow";
import { Button } from "../../src/ui/Button";
import { FixtureSession } from "./FixtureSession";

function ShellFixture() {
  const native = new FixtureSession();
  const store = createStore(native);
  const preferences = createPreferences();
  const result = signal("");
  const delayed = async () => {
    native.hold = true;
    const pending = store.feature.read("memory", { botId: "fixture-bot-a" });
    await store.select("fixture-bot-b");
    native.release();
    try { await pending; result.set("错误：接受了迟到结果"); }
    catch { result.set("已拒绝迟到结果"); }
  };
  cleanup(() => { store.close(); preferences.close(); });
  return <View class="flex-1"><MainWindow store={store} preferences={preferences} chat={() => <View class="flex-1 items-center justify-center gap-4"><Text testID="selected-bot-name" class="text-base text-foreground">当前 Bot：{String(store.bot().name ?? "")}</Text><Text class="text-base text-foreground">隔离 Shell fixture · 无 Host 网络</Text><Button label="测试迟到读取" onPress={() => void delayed()} /><Button label="模拟截断空 Bot 列表" onPress={() => { native.incompleteEmptyRoster = true; store.tick(); }} /><Text testID="read-result" class="text-sm text-foreground">{result()}</Text></View>} /></View>;
}

mount(() => <Window id="main" title="Codync · isolated fixture" defaultSize={{ width: 1200, height: 800 }} titleBar={{ style: "hidden", height: 56, controlsOffset: { x: 12, y: 22 } }}><ShellFixture /></Window>);

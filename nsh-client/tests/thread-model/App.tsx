import { cleanup, mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createStore } from "../../src/app/store";
import { ThreadActions } from "../../src/features/chat/ThreadTools";
import { Button } from "../../src/ui/Button";
import { ModelFixtureSession } from "./fixture";

function ModelFixture() {
  const native = new ModelFixtureSession();
  const store = createStore(native);
  const requests = () => { store.state(); return JSON.stringify(native.calls.map(call => call.body)); };
  cleanup(store.close);
  return <View class="flex-1 gap-4 bg-background p-6">
    <Text role="header" class="text-lg font-semibold text-foreground">Selected thread model fixture</Text>
    <Text class="text-sm text-muted-foreground">真实 TSX 控件与 store；独立 NSH app 不含任何自定义 Rust crate，无 Host、Remote、凭据或模型请求。</Text>
    <View class="flex-row items-center justify-between rounded-lg border border-border bg-card p-4">
      <Text class="flex-1 text-sm text-foreground">验收选中线程的模型设置</Text>
      <ThreadActions store={store} botId="owner" task={native.task} />
    </View>
    <Button label="下次回执为 Unknown" onPress={() => { native.outcome = "unknown"; store.notify("fixture 将保留下一次 Unknown。"); }} />
    <Button label="Host 未支持模型切换" onPress={() => { native.capability = false; store.notify("fixture 将拒绝模型切换能力。"); }} />
    <Text class="text-xs text-muted-foreground">{store.notice()}</Text>
    <Text testID="model-fixture-requests" class="line-clamp-2 text-xs text-muted-foreground">{requests()}</Text>
  </View>;
}

mount(() => <Window id="main" title="Codync · selected model fixture" defaultSize={{ width: 1000, height: 760 }}><ModelFixture /></Window>);

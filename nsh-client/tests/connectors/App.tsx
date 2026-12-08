import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createStore } from "../../src/app/store";
import { ExtensionsPage } from "../../src/features/extensions/ExtensionsPage";
import { Button } from "../../src/ui/Button";
import { ConnectorFixtureSession } from "./fixture";

function ConnectorFixture() {
  const native = new ConnectorFixtureSession();
  const store = createStore(native);
  const show = signal(true);
  const proof = () => { store.state(); return JSON.stringify(native.proof()); };
  cleanup(store.close);
  return <View class="flex-1 bg-background">
    <View class="flex-row flex-wrap items-center gap-2 border-b border-border p-2">
      <Text class="text-xs text-muted-foreground">隔离 TSX/store · 无 Rust、Host 或网络</Text>
      <Button label="下次安装 Unknown" onPress={() => { native.outcome = "unknown"; }} />
      <Button label="重挂载扩展页" onPress={() => show.update(value => !value)} />
      <Button label="切换离线" onPress={() => { native.online = !native.online; store.tick(); }} />
    </View>
    <If when={show()}><ExtensionsPage client={store.feature} /></If>
    <Text testID="connector-fixture-proof" class="line-clamp-2 text-xs text-muted-foreground">{proof()}</Text>
  </View>;
}

mount(() => <Window id="main" title="Codync · Connector fixture" defaultSize={{ width: 1100, height: 800 }}><ConnectorFixture /></Window>);

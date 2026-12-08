import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createStore } from "../../src/app/store";
import { ExtensionsPage } from "../../src/features/extensions/ExtensionsPage";
import { RoutinesPage } from "../../src/features/routines/RoutinesPage";
import { Button } from "../../src/ui/Button";
import { CapabilityFixture } from "./fixture";

function Fixture() {
  const native = new CapabilityFixture();
  const store = createStore(native);
  const page = signal("extensions");
  const mounted = signal(true);
  cleanup(store.close);
  const proof = () => { store.state(); return JSON.stringify({ calls: native.calls.map(row => ({ method: row.method, id: row.body.id, rotate: row.body.rotate ?? null })), acks: native.acks.length, retained: store.mutationReceipts().map(row => ({ outcome: row.outcome, method: row.method })), leaked: JSON.stringify(store.mutationReceipts()).includes("fixture-hook-key") || JSON.stringify(store.mutationReceipts()).includes("fixture-state") }); };
  return <View class="flex-1 min-h-0 bg-background">
    <View class="flex-row flex-wrap gap-2 border-b border-border p-2">
      <Text class="text-xs text-muted-foreground">隔离 TSX/store · 无 native 构建、Host 或网络</Text>
      <Button label="Extensions 页面" onPress={() => page.set("extensions")} /><Button label="Routines 页面" onPress={() => page.set("routines")} />
      <Button label="下次结果未知" onPress={() => { native.outcome = "unknown"; }} /><Button label="重挂载页面" onPress={() => mounted.update(value => !value)} />
    </View>
    <If when={mounted()}><If when={page() === "extensions"} else={<RoutinesPage client={store.feature} />}><ExtensionsPage client={store.feature} /></If></If>
    <Text testID="capability-proof" class="text-xs line-clamp-2">{`proof:${proof()}`}</Text>
  </View>;
}

mount(() => <Window id="main" title="Connector OAuth and Webhook fixture" defaultSize={{ width: 1100, height: 800 }}><Fixture /></Window>);

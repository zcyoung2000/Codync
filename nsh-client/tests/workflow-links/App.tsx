import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { JsonObject } from "../../src/features/contracts";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";
import type { Camera, Size } from "../../src/features/workflows/camera";
import { WorkflowPins } from "../../src/features/workflows/WorkflowPins";
import { createWorkflowPinStore } from "../../src/features/workflows/pins";
import { Button } from "../../src/ui/Button";
import { linkClient } from "./fixture";

function Fixture() {
  const request = signal<JsonObject>({ count: 0 });
  const screen = signal("page");
  const focus = signal<string | null>(null);
  const snapshot = signal<{ camera: Camera; viewport: Size } | null>(null);
  const pins = createWorkflowPinStore();
  const client = linkClient(request.set);
  return <View class="flex-1 min-h-0 bg-background">
    <View class="flex-row items-center gap-3 px-3 py-1"><Text class="flex-1 text-xs text-muted-foreground">隔离拖线／小地图／本机置顶 · 无 Session／网络</Text><Button label="返回侧栏夹具" onPress={() => screen.set("roster")} /></View>
    <If when={screen() === "page"}><WorkflowsPage client={client} pins={pins} initialWorkflowId={focus()} onCameraChange={(camera, viewport) => snapshot.set({ camera, viewport })} /></If>
    <If when={screen() === "roster"}><View class="flex-row flex-1"><View class="w-64 border-r border-border bg-card"><WorkflowPins client={client} pins={pins} onOpen={id => { focus.set(id); screen.set("page"); }} /><Text class="p-3 text-sm text-muted-foreground">Bots 侧栏占位；不加载冻结聊天／线程测试。</Text></View></View></If>
    <Text class="text-[10px] text-muted-foreground line-clamp-1">{`proof:${JSON.stringify({ ...request(), pins: pins.ids(), pinReady: pins.ready(), screen: screen(), ...snapshot() })}`}</Text>
  </View>;
}
mount(() => <Window id="main" title="Workflow links minimap pins" defaultSize={{ width: 1200, height: 800 }}><Fixture /></Window>);

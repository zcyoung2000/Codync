import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { JsonObject } from "../../src/features/contracts";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";
import { drawingClient } from "./fixture";

function Fixture() {
  const request = signal<JsonObject>({ count: 0 });
  const client = drawingClient(request.set);
  return <View class="flex-1 min-h-0 bg-background">
    <Text class="px-3 py-2 text-xs text-muted-foreground">隔离笔迹夹具 · 脚本 FeatureClient · 无 native Session 或网络</Text>
    <WorkflowsPage client={client} />
    <Text testID="drawing-proof" class="text-xs text-muted-foreground line-clamp-1">{`proof:${JSON.stringify(request())}`}</Text>
  </View>;
}

mount(() => <Window id="main" title="Workflow drawing fixture" defaultSize={{ width: 1300, height: 850 }}><Fixture /></Window>);

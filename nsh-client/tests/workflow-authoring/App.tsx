import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { JsonObject } from "../../src/features/contracts";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";
import { authoringClient } from "./fixture";

function Fixture() {
  const request = signal<JsonObject>({ count: 0 });
  const client = authoringClient(request.set);
  return <View class="flex-1 min-h-0 bg-background">
    <Text class="px-3 py-2 text-xs text-muted-foreground">隔离图编辑 · 官方只读校验器 · 无 native Session 或网络</Text>
    <WorkflowsPage client={client} />
    <Text testID="authoring-proof" class="text-xs text-muted-foreground line-clamp-2">{`proof:${JSON.stringify(request())}`}</Text>
  </View>;
}

mount(() => <Window id="main" title="Workflow authoring contract" defaultSize={{ width: 1400, height: 950 }}><Fixture /></Window>);

import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { FeatureClient, Json } from "../../src/features/contracts";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";
import { copy, graph } from "./fixture";

function Fixture() {
  const commands = signal(0);
  const workflows = [
    { id: "camera-a", title: "Release pipeline", source: "graph", editMode: "outline", revision: 9, enabled: true, graph: copy(graph) },
    { id: "camera-readonly", title: "Read only pipeline", source: "graph", editMode: "readOnly", revision: 2, enabled: true, graph: copy(graph) },
  ];
  const client: FeatureClient = {
    online: () => true, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body): Promise<Json> {
      if (method === "workflows") return { workflows: copy(workflows) };
      if (method === "workflow") return { workflow: copy(workflows.find(value => value.id === body.id)!) };
      if (method === "workflowVersions") return { versions: [] };
      throw new Error(`Unexpected camera fixture read: ${method}`);
    },
    async mutate() { commands.update(value => value + 1); throw new Error("Camera navigation must not dispatch a Host mutation"); },
  };
  return <View class="flex-1 min-h-0 bg-background">
    <Text class="px-3 py-2 text-xs text-muted-foreground">隔离画布导航 · 仅 TSX · 无 Host 或网络</Text>
    <WorkflowsPage client={client} />
    <Text testID="camera-page-proof" class="text-xs text-muted-foreground">{`commands:${commands()}`}</Text>
  </View>;
}

mount(() => <Window id="main" title="Workflow camera page fixture" defaultSize={{ width: 1200, height: 800 }}><Fixture /></Window>);

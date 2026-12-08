import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";
import { Button } from "../../src/ui/Button";
import { WorkflowFixtureClient } from "./fixture";

function RunFixture() {
  const client = new WorkflowFixtureClient();
  const revision = signal(0);
  const show = signal(true);
  const originalMutate = client.mutate.bind(client);
  client.mutate = async (method, body) => { const result = await originalMutate(method, body); revision.update(value => value + 1); return result; };
  const commands = () => { revision(); return `commands:${JSON.stringify(client.mutations)}`; };
  return <View class="flex-1 bg-background">
    <View class="flex-row flex-wrap items-center gap-2 border-b border-border p-2"><Text class="text-xs text-muted-foreground">隔离 TSX fixture，无 Rust / Host / 网络</Text><Button label="下次结果未知" onPress={() => { client.nextOutcome = "unknown"; }} /><Button label="切换页面挂载" onPress={() => show.update(value => !value)} /></View>
    <If when={show()}><WorkflowsPage client={client} /></If>
    <Text testID="workflow-fixture-commands" class="line-clamp-2 text-xs text-muted-foreground">{commands()}</Text>
  </View>;
}

mount(() => <Window id="main" title="Codync · Workflow runs fixture" defaultSize={{ width: 1180, height: 800 }}><RunFixture /></Window>);

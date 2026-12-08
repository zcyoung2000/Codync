import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { JsonObject } from "../../src/features/contracts";
import type { Camera, Size } from "../../src/features/workflows/camera";
import { WorkflowCanvas } from "../../src/features/workflows/WorkflowCanvas";
import { Button } from "../../src/ui/Button";
import { copy, linkGraph } from "./fixture";

function Fixture() {
  const graph = signal<JsonObject>(copy(linkGraph));
  const edits = signal(0);
  const workflowId = signal("links");
  const editable = signal(true);
  const snapshot = signal<{ camera: Camera; viewport: Size } | null>(null);
  return <View class="flex-1 min-h-0 bg-background">
    <View class="flex-row gap-2 p-2"><Button label="切换图身份" onPress={() => workflowId.set("other")} /><Button label="切换只读" onPress={() => editable.set(false)} /></View>
    <WorkflowCanvas workflowId={workflowId()} ready graph={graph()} editable={editable()} selectedNode={null} onSelect={() => {}} onMove={() => { throw new Error("Unexpected move"); }} onDraw={next => { graph.set(next); edits.update(count => count + 1); }} onCameraChange={(camera, viewport) => snapshot.set({ camera, viewport })} />
    <Text class="text-[10px] line-clamp-1">{`proof:${JSON.stringify({ graph: graph(), edits: edits(), workflowId: workflowId(), ...snapshot() })}`}</Text>
  </View>;
}
mount(() => <Window id="main" title="Workflow direct connection fixture" defaultSize={{ width: 1200, height: 800 }}><Fixture /></Window>);

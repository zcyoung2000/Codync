import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { array, object, type JsonObject } from "../../src/features/contracts";
import { WorkflowCanvas } from "../../src/features/workflows/WorkflowCanvas";
import type { Camera, Size } from "../../src/features/workflows/camera";
import { Button } from "../../src/ui/Button";
import { copy, graph } from "./fixture";

function Fixture() {
  const current = signal<JsonObject>(copy(graph));
  const workflowId = signal("camera-a");
  const editable = signal(true);
  const selection = signal<string | null>(null);
  const moves = signal(0);
  const snapshot = signal<{ camera: Camera; viewport: Size } | null>(null);
  return <View class="flex-1 min-h-0 bg-background">
    <View class="flex-row flex-wrap gap-2 p-2">
      <Button label="空画布" onPress={() => { current.set({ nodes: [], edges: [], strokes: [] }); workflowId.set("empty"); }} />
      <Button label="只读画布" onPress={() => { editable.set(false); }} />
    </View>
    <WorkflowCanvas workflowId={workflowId()} ready graph={current()} editable={editable()} selectedNode={selection()} onSelect={selection.set}
      onCameraChange={(camera, viewport) => snapshot.set({ camera, viewport })}
      onMove={(id, delta) => {
        moves.update(value => value + 1);
        current.update(value => ({ ...value, nodes: array(value.nodes).map(object).map(node => node.id === id ? { ...node, at: { x: Number(object(node.at).x) + delta.x, y: Number(object(node.at).y) + delta.y } } : node) }));
      }} />
    <Text testID="camera-proof" class="text-xs line-clamp-1">{`proof:${JSON.stringify({ ...snapshot(), selection: selection(), moves: moves(), graph: current(), workflowId: workflowId(), editable: editable() })}`}</Text>
  </View>;
}

mount(() => <Window id="main" title="Workflow camera gesture fixture" defaultSize={{ width: 1200, height: 800 }}><Fixture /></Window>);

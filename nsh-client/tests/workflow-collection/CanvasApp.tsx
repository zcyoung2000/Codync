import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { JsonObject } from "../../src/features/contracts";
import { WorkflowCanvas } from "../../src/features/workflows/WorkflowCanvas";
import type { Camera, Size } from "../../src/features/workflows/camera";
import { collectionGraph, copy } from "./fixture";

function Fixture() {
  const graph = signal<JsonObject>(copy(collectionGraph));
  const selected = signal<string[]>([]);
  const edits = signal(0);
  const snapshot = signal<{ camera: Camera; viewport: Size } | null>(null);
  return <View class="flex-1 min-h-0 bg-background">
    <WorkflowCanvas workflowId="collection" graph={graph()} ready editable selectedNode={selected().length === 1 ? selected()[0] : null} selectedNodes={selected()} onSelect={id => selected.set([id])} onSelection={selected.set}
      onMove={() => { throw new Error("Collection must use atomic graph edit"); }} onCameraChange={(camera, viewport) => snapshot.set({ camera, viewport })}
      onDraw={next => { graph.set(next); edits.update(count => count + 1); }} />
    <Text class="text-xs line-clamp-1">{`proof:${JSON.stringify({ graph: graph(), selected: selected(), edits: edits(), ...snapshot() })}`}</Text>
  </View>;
}
mount(() => <Window id="main" title="Workflow selection gesture fixture" defaultSize={{ width: 1200, height: 900 }}><Fixture /></Window>);

import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { array, object, type FeatureClient, type JsonObject } from "../../src/features/contracts";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";

const copy = <Value,>(value: Value): Value => JSON.parse(JSON.stringify(value));
const originalGraph: JsonObject = {
  nodes: [
    { id: "prompt-a", kind: "prompt", at: { x: 32, y: 32 }, locked: false, fields: { title: "Prompt", text: "Review the release notes and preserve the existing fields." } },
    { id: "note-a", kind: "note", at: { x: 32, y: 300 }, size: { width: 220, height: 224 }, locked: false, fields: { title: "Note", text: "Keep this note's stored height." } },
    { id: "locked-a", kind: "agent", at: { x: 760, y: 32 }, size: { width: 350, height: 240 }, locked: true, fields: { title: "Locked", task: "Locked node" } },
  ],
  edges: [{ id: "prompt-note", from: "prompt-a", to: "note-a", type: "text" }],
  strokes: [],
};

function Fixture() {
  const request = signal("");
  const workflows = new Map(["editable", "readonly", "scripted"].map(id => [id, {
    id, title: id === "editable" ? "Editable" : id === "readonly" ? "Read only" : "Scripted",
    source: id === "scripted" ? "script" : "graph", editMode: id === "readonly" ? "readOnly" : "outline",
    graph: copy(originalGraph), revision: 7, enabled: true,
  }]));
  const client: FeatureClient = {
    online: () => true, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body) {
      if (method === "workflows") return { workflows: [...workflows.values()].map(value => copy(value)) };
      if (method === "workflow") return { workflow: copy(workflows.get(String(body.id))!) };
      if (method === "workflowVersions") return { versions: [] };
      throw new Error(`Unsupported fixture read ${method}`);
    },
    async mutate(method, body) {
      if (method !== "saveWorkflowGraph" || body.id !== "editable") throw new Error("Unexpected fixture mutation");
      const current = workflows.get("editable")!;
      const graph = object(body.graph);
      for (const node of array(graph.nodes).map(object)) {
        if (node.size && (typeof object(node.size).width !== "number" || typeof object(node.size).height !== "number")) throw new Error("Host Size requires both width and height");
      }
      current.graph = copy(graph);
      current.revision++;
      request.set(JSON.stringify({ method, body }));
      return { id: "fixture-save", outcome: "succeeded", message: "Fixture saved", value: { workflow: copy(current) } };
    },
  };
  return <View class="flex-1 min-h-0 bg-background">
    <Text class="px-3 py-2 text-xs text-muted-foreground">隔离 TSX 节点宽度夹具；无自定义 Rust 模块、Host 或网络请求。</Text>
    <WorkflowsPage client={client} />
    <Text testID="width-fixture-request" class="line-clamp-1 text-xs">{`request:${request()}`}</Text>
  </View>;
}

mount(() => <Window id="main" title="Workflow node width fixture" defaultSize={{ width: 1400, height: 900 }}><Fixture /></Window>);

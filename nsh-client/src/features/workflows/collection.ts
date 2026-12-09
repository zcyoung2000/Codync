import { array, number, object, string, type JsonObject } from "../contracts";
import type { Bounds, Point } from "./camera";

const snap = (value: number) => Math.round(value / 8) * 8;
const nodes = (graph: JsonObject) => array(graph.nodes).map(object);

export function chooseWorkflowNodes(current: readonly string[], id: string, extend: boolean): string[] {
  const next = new Set(extend || current.includes(id) ? current : [id]);
  if (extend) next.has(id) ? next.delete(id) : next.add(id);
  return [...next];
}

export function marqueeWorkflowNodes(graph: JsonObject, boxes: (Bounds & { id: string })[], from: Point, to: Point, base: readonly string[] = []): string[] {
  const current = nodes(graph);
  const picked = new Set(base.filter(id => current.some(node => node.id === id)));
  for (const box of boxes) {
    if (current.find(node => node.id === box.id)?.locked === true) continue;
    if (box.x < Math.max(from.x, to.x) && box.x + box.width > Math.min(from.x, to.x) && box.y < Math.max(from.y, to.y) && box.y + box.height > Math.min(from.y, to.y)) picked.add(box.id);
  }
  return [...picked];
}

function bounded(graph: JsonObject): JsonObject {
  if (array(graph.nodes).length > 200 || array(graph.edges).length > 400 || new TextEncoder().encode(JSON.stringify(graph)).length > 1024 * 1024) throw new Error("集合编辑超过工作流的节点、连线或 1 MiB 限制；草稿未改变。");
  for (const node of nodes(graph)) {
    const at = object(node.at);
    if (typeof at.x !== "number" || typeof at.y !== "number" || !Number.isFinite(at.x) || !Number.isFinite(at.y) || Math.abs(at.x) > 1_000_000 || Math.abs(at.y) > 1_000_000) throw new Error("集合编辑超出工作流坐标范围；草稿未改变。");
  }
  return graph;
}

export function moveWorkflowNodes(graph: JsonObject, selected: readonly string[], delta: Point): JsonObject {
  if (!Number.isFinite(delta.x) || !Number.isFinite(delta.y)) return graph;
  let changed = false;
  const next = nodes(graph).map(node => {
    if (!selected.includes(string(node.id)) || node.locked === true) return node;
    const at = object(node.at);
    const point = { x: snap(number(at.x) + delta.x), y: snap(number(at.y) + delta.y) };
    if (point.x === at.x && point.y === at.y) return node;
    changed = true;
    return { ...node, at: { ...at, ...point } };
  });
  return changed ? bounded({ ...graph, nodes: next }) : graph;
}

export function deleteWorkflowNodes(graph: JsonObject, selected: readonly string[]): JsonObject {
  const dropped = new Set(nodes(graph).filter(node => selected.includes(string(node.id)) && node.locked !== true).map(node => string(node.id)));
  if (!dropped.size) return graph;
  return { ...graph, nodes: nodes(graph).filter(node => !dropped.has(string(node.id))), edges: array(graph.edges).filter(raw => !dropped.has(string(object(raw).from)) && !dropped.has(string(object(raw).to))) };
}

export function duplicateWorkflowNodes(graph: JsonObject, selected: readonly string[], makeId: () => string = () => crypto.randomUUID()): { graph: JsonObject; ids: string[] } {
  const originals = nodes(graph).filter(node => selected.includes(string(node.id)));
  if (!originals.length) return { graph, ids: [] };
  const ids = new Map<string, string>();
  const used = new Set(nodes(graph).map(node => string(node.id)));
  const copies = originals.map(node => {
    const id = makeId();
    if (!id || used.has(id)) throw new Error("副本编号冲突；草稿未改变。");
    used.add(id); ids.set(string(node.id), id);
    return { ...JSON.parse(JSON.stringify(node)) as JsonObject, id, at: { ...object(node.at), x: snap(number(object(node.at).x) + 16), y: snap(number(object(node.at).y) + 16) } };
  });
  const copiedEdges = array(graph.edges).flatMap(raw => {
    const edge = object(raw); const from = ids.get(string(edge.from)); const to = ids.get(string(edge.to));
    if (!from || !to) return [];
    const branch = string(edge.branch);
    const id = `${from}${branch ? `.${branch}` : ""}>${to}:${string(edge.id).endsWith(":order") ? "order" : "text"}`;
    return [{ ...JSON.parse(JSON.stringify(edge)) as JsonObject, id, from, to }];
  });
  return { graph: bounded({ ...graph, nodes: [...nodes(graph), ...copies], edges: [...array(graph.edges), ...copiedEdges] }), ids: [...ids.values()] };
}

export class WorkflowCollectionMove {
  private active = true;
  readonly ids: string[];
  constructor(readonly workflowId: string, readonly graph: JsonObject, ids: readonly string[], private readonly scale: number) { this.ids = [...ids]; }
  finish(workflowId: string, graph: JsonObject, selected: readonly string[], editable: boolean, translation: Point): JsonObject | null {
    const active = this.active; this.active = false;
    if (!active || !editable || workflowId !== this.workflowId || graph !== this.graph || selected.length !== this.ids.length || this.ids.some(id => !selected.includes(id)) || !Number.isFinite(this.scale) || this.scale <= 0) return null;
    return moveWorkflowNodes(graph, this.ids, { x: translation.x / this.scale, y: translation.y / this.scale });
  }
}

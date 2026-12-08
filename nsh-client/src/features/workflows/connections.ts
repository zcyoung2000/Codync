import { array, number, object, string, type JsonObject } from "../contracts";
import type { Camera, Point } from "./camera";
import { workflowNodeSize, workflowNodeWidth } from "./node-size";

export const workflowConnectionHasInput = (node: JsonObject) => ["agent", "condition", "approval", "output"].includes(string(node.kind));

export function workflowConnectionOutputs(node: JsonObject): string[] {
  if (node.kind === "condition") return ["yes", "no"];
  return ["trigger", "prompt", "agent", "approval"].includes(string(node.kind)) ? [""] : [];
}

export function workflowConnectionAnchor(node: JsonObject, branch: string | null, side: "input" | "output", measuredHeight?: number): Point {
  const width = workflowNodeWidth(node);
  const height = measuredHeight ?? number(workflowNodeSize(node, width).height);
  return { x: number(object(node.at).x) + (side === "output" ? width + 14 : -14), y: number(object(node.at).y) + height * (side === "output" && node.kind === "condition" ? branch === "yes" ? 0.32 : 0.72 : 0.5) };
}

export function workflowInputAt(graph: JsonObject, point: Point, scale: number, heights?: ReadonlyMap<string, number>): string | null {
  if (!Number.isFinite(scale) || scale <= 0 || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return null;
  const nodes = array(graph.nodes).map(object);
  for (let index = nodes.length - 1; index >= 0; index--) {
    const node = nodes[index];
    if (!workflowConnectionHasInput(node)) continue;
    const anchor = workflowConnectionAnchor(node, null, "input", heights?.get(string(node.id)));
    if (Math.abs(point.x - anchor.x) <= 11 && Math.abs(point.y - anchor.y) <= 11) return string(node.id);
  }
  return null;
}

export class WorkflowLinkGesture {
  private active = true;
  private released = false;
  readonly camera: Camera;
  constructor(readonly workflowId: string, readonly graph: JsonObject, readonly from: string, readonly branch: string, readonly pointer: number, camera: Camera, readonly mode: string) { this.camera = { ...camera }; }
  matches(workflowId: string, graph: JsonObject, editable: boolean, mode: string): boolean { return this.active && workflowId === this.workflowId && graph === this.graph && editable && mode === this.mode; }
  release(pointer: number): boolean { if (!this.active || this.released || pointer !== this.pointer) return false; this.released = true; return true; }
  cancel(): void { this.active = false; }
}

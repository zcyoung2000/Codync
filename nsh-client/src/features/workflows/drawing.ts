import { array, object, string, type JsonObject } from "../contracts";
import { worldPoint, type Camera, type Point } from "./camera";

export type WorkflowDrawingTool = "pen" | "marker" | "eraser";
export const MAX_WORKFLOW_STROKES = 500;
export const MAX_WORKFLOW_STROKE_POINTS = 2000;
const validPoint = (point: Point) => Number.isFinite(point.x) && Number.isFinite(point.y) && Math.abs(point.x) <= 1_000_000 && Math.abs(point.y) <= 1_000_000;
export const isWorkflowDrawingTool = (tool: string): tool is WorkflowDrawingTool => ["pen", "marker", "eraser"].includes(tool);

export function workflowDrawingProblem(graph: JsonObject): string | null {
  if (!Array.isArray(graph.strokes) || graph.strokes.length > MAX_WORKFLOW_STROKES) return "工作流最多 500 条笔迹。";
  for (const raw of graph.strokes) {
    const stroke = object(raw);
    if (!string(stroke.id) || !Array.isArray(stroke.points) || stroke.points.length > MAX_WORKFLOW_STROKE_POINTS) return "每条笔迹需要编号，且最多 2000 个采样点。";
    if (!["pen", "marker"].includes(string(stroke.brush))) return "工作流包含不支持的画笔；原笔迹保留。";
    if (typeof stroke.color !== "string" || typeof stroke.width !== "number" || !Number.isFinite(stroke.width) || stroke.width < 0 || stroke.width > 100_000) return "笔迹需要颜色和有效宽度。";
    for (const rawPoint of stroke.points) {
      const point = object(rawPoint);
      if (typeof point.x !== "number" || typeof point.y !== "number" || !validPoint({ x: point.x, y: point.y })) return "笔迹坐标超出工作流范围。";
    }
  }
  return null;
}

export class WorkflowInkGesture {
  private points: Point[] = [];
  private next: JsonObject;
  private problem: string | null = null;
  private active = true;
  private readonly camera: Camera;

  constructor(readonly workflowId: string, readonly graph: JsonObject, readonly tool: WorkflowDrawingTool, camera: Camera, at: Point, private readonly color = "#1c1c1e", private readonly id: string = crypto.randomUUID()) {
    this.camera = { ...camera };
    this.next = graph;
    this.problem = workflowDrawingProblem(graph);
    if (!workflowId || !Number.isFinite(camera.scale) || camera.scale < 0.25 || camera.scale > 2 || !Number.isFinite(camera.x) || !Number.isFinite(camera.y)) this.problem = "当前画布尚未准备好。";
    if (tool !== "eraser" && array(graph.strokes).length >= MAX_WORKFLOW_STROKES) this.problem = "工作流最多 500 条笔迹。";
    if (!this.problem && tool !== "eraser") this.sample(at);
  }

  matches(workflowId: string, graph: JsonObject, editable: boolean, tool: string): boolean {
    return this.active && editable && workflowId === this.workflowId && graph === this.graph && tool === this.tool;
  }

  sample(surface: Point): void {
    if (!this.active || this.problem) return;
    const at = worldPoint(this.camera, surface);
    if (!validPoint(at)) { this.problem = "笔迹坐标超出工作流范围，本次绘制未保存。"; return; }
    if (this.tool === "eraser") {
      const strokes = array(this.next.strokes).filter(raw => !array(object(raw).points).some(rawPoint => {
        const point = object(rawPoint);
        return Math.hypot(Number(point.x) - at.x, Number(point.y) - at.y) <= 8 / this.camera.scale;
      }));
      if (strokes.length !== array(this.next.strokes).length) this.next = { ...this.next, strokes };
      return;
    }
    const last = this.points[this.points.length - 1];
    if (last && Math.hypot(at.x - last.x, at.y - last.y) < 1.5 / this.camera.scale) return;
    if (this.points.length >= MAX_WORKFLOW_STROKE_POINTS) { this.problem = "本次笔迹超过 2000 个采样点，未保存；请分段绘制。"; return; }
    this.points.push(at);
    this.next = { ...this.graph, strokes: [...array(this.graph.strokes), { id: this.id, brush: this.tool, color: this.color, width: (this.tool === "pen" ? 2.5 : 14) / this.camera.scale, points: this.points.map(point => ({ ...point })) }] };
  }

  preview(): JsonObject { return this.problem || !this.active ? this.graph : this.next; }
  error(): string | null { return this.problem; }
  cancel(): void { this.active = false; }

  finish(workflowId: string, graph: JsonObject, editable: boolean, tool: string): JsonObject | null {
    const allowed = this.matches(workflowId, graph, editable, tool);
    this.active = false;
    if (!allowed || this.problem || this.next === this.graph || this.tool !== "eraser" && this.points.length < 2) return null;
    if (new TextEncoder().encode(JSON.stringify(this.next)).length > 1024 * 1024) { this.problem = "工作流超过 1 MiB，本次绘制未保存。"; return null; }
    return this.next;
  }
}

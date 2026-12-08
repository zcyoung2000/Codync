import { Canvas, Text, token, View } from "nsh";
import { array, number, object, string, type JsonObject } from "../contracts";
import { type Bounds, type Camera, type Point, type Size } from "./camera";
import { workflowNodeSize, workflowNodeWidth } from "./node-size";

export const WORKFLOW_MAP_SIZE = { width: 160, height: 100 };
const MAP = WORKFLOW_MAP_SIZE;

export function workflowMapRects(graph: JsonObject, heights?: ReadonlyMap<string, number>): Bounds[] {
  return array(graph.nodes).map(object).map(node => ({ x: number(object(node.at).x), y: number(object(node.at).y), width: workflowNodeWidth(node), height: ["note", "shape"].includes(string(node.kind)) ? number(workflowNodeSize(node, workflowNodeWidth(node)).height) : heights?.get(string(node.id)) ?? number(workflowNodeSize(node, workflowNodeWidth(node)).height) }));
}

export function workflowMapBounds(rects: Bounds[]): Bounds {
  if (!rects.length) return { x: -80, y: -80, width: 160, height: 160 };
  const left = Math.min(...rects.map(rect => rect.x)) - 80;
  const top = Math.min(...rects.map(rect => rect.y)) - 80;
  return { x: left, y: top, width: Math.max(...rects.map(rect => rect.x + rect.width)) + 80 - left, height: Math.max(...rects.map(rect => rect.y + rect.height)) + 80 - top };
}

export const workflowMapPoint = (point: Point, bounds: Bounds): Point => ({ x: (point.x - bounds.x) / Math.max(bounds.width, 1) * MAP.width, y: (point.y - bounds.y) / Math.max(bounds.height, 1) * MAP.height });

export function minimapCameraAt(camera: Camera, viewport: Size, graph: JsonObject, point: Point, heights?: ReadonlyMap<string, number>): Camera {
  if (!Number.isFinite(point.x) || !Number.isFinite(point.y)) return camera;
  const bounds = workflowMapBounds(workflowMapRects(graph, heights));
  const world = { x: bounds.x + Math.max(0, Math.min(MAP.width, point.x)) / MAP.width * bounds.width, y: bounds.y + Math.max(0, Math.min(MAP.height, point.y)) / MAP.height * bounds.height };
  return { ...camera, x: viewport.width / 2 - world.x * camera.scale, y: viewport.height / 2 - world.y * camera.scale };
}

export function WorkflowMinimap(props: { graph: JsonObject; camera: Camera; viewport: Size; heights?: ReadonlyMap<string, number>; disabled?: boolean; onJump: (camera: Camera) => void }) {
  const rects = () => workflowMapRects(props.graph, props.heights);
  const bounds = () => workflowMapBounds(rects());
  const view = () => ({ x: -props.camera.x / props.camera.scale, y: -props.camera.y / props.camera.scale, width: props.viewport.width / props.camera.scale, height: props.viewport.height / props.camera.scale });
  const frame = () => workflowMapPoint(view(), bounds());
  const far = () => workflowMapPoint({ x: view().x + view().width, y: view().y + view().height }, bounds());
  return <View testID="workflow-minimap" accessibilityLabel="工作流小地图" accessibilityHint="点击小地图将画布中心定位到该处" role="group" class="absolute bottom-4 right-4 overflow-hidden rounded-md border border-border bg-card shadow-md" style={{ width: MAP.width, height: MAP.height }}>
    <Canvas testID="workflow-minimap-canvas" class="absolute inset-0" draw={context => {
      context.fillStyle = token("card"); context.fillRect(0, 0, MAP.width, MAP.height);
      context.fillStyle = token("muted-foreground");
      for (const rect of rects()) {
        const at = workflowMapPoint(rect, bounds()); const end = workflowMapPoint({ x: rect.x + rect.width, y: rect.y + rect.height }, bounds());
        context.fillRect(at.x, at.y, Math.max(2, end.x - at.x), Math.max(2, end.y - at.y));
      }
      const start = frame(); const end = far();
      context.strokeStyle = token("primary"); context.lineWidth = 1.5; context.strokeRect(start.x, start.y, Math.max(8, end.x - start.x), Math.max(8, end.y - start.y));
    }} />
    <View testID="workflow-minimap-hit-area" role="button" accessibilityLabel="定位小地图中心" disabled={props.disabled} class="absolute inset-0" onPress={event => { if (!props.disabled) props.onJump(minimapCameraAt(props.camera, props.viewport, props.graph, event.position, props.heights)); }}>
      <Text class="absolute bottom-1 right-2 rounded bg-card/80 px-1 text-[10px] text-muted-foreground">小地图</Text>
    </View>
  </View>;
}

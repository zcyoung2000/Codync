export interface Point { x: number; y: number }
export interface Camera extends Point { scale: number }
export interface Size { width: number; height: number }
export interface Bounds extends Point, Size {}

export const MIN_SCALE = 0.25;
export const MAX_SCALE = 2;
export const ZOOM_STEP = 1.2;
export const FIT_MARGIN = 64;

export const clampScale = (scale: number) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, scale));

export function worldPoint(camera: Camera, point: Point): Point {
  return { x: (point.x - camera.x) / camera.scale, y: (point.y - camera.y) / camera.scale };
}

export function zoomAt(camera: Camera, anchor: Point, factor: number): Camera {
  if (!Number.isFinite(factor) || factor <= 0) return camera;
  const scale = clampScale(camera.scale * factor);
  const world = worldPoint(camera, anchor);
  return { x: anchor.x - world.x * scale, y: anchor.y - world.y * scale, scale };
}

export function fitCamera(nodes: Bounds[], viewport: Size): Camera {
  if (!nodes.length) return { x: viewport.width / 2, y: viewport.height / 2, scale: 1 };
  const minX = Math.min(...nodes.map(node => node.x));
  const minY = Math.min(...nodes.map(node => node.y));
  const maxX = Math.max(...nodes.map(node => node.x + node.width));
  const maxY = Math.max(...nodes.map(node => node.y + node.height));
  const width = Math.max(maxX - minX, 1);
  const height = Math.max(maxY - minY, 1);
  const scale = clampScale(Math.min(Math.max(viewport.width - FIT_MARGIN * 2, 1) / width, Math.max(viewport.height - FIT_MARGIN * 2, 1) / height));
  return { scale, x: (viewport.width - width * scale) / 2 - minX * scale, y: (viewport.height - height * scale) / 2 - minY * scale };
}

export function wheelCamera(camera: Camera, input: { delta: Point; deltaMode: "points" | "lines"; control: boolean; platform: boolean }, anchor: Point): Camera {
  if (!input.control && !input.platform) return { ...camera, x: camera.x - input.delta.x, y: camera.y - input.delta.y };
  const pinch = input.control && !input.platform && input.deltaMode === "points" && Math.abs(input.delta.y) < 50;
  return zoomAt(camera, anchor, Math.exp(-input.delta.y * (pinch ? 0.007 : 0.002)));
}

export function nodeDragDelta(translation: Point, scale: number): Point {
  return { x: translation.x / scale, y: translation.y / scale };
}

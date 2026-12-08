import { object, type JsonObject } from "../contracts";

const defaultWidths: Record<string, number> = { prompt: 296, agent: 350, condition: 320, note: 220 };
const defaultHeights: Record<string, number> = { trigger: 168, prompt: 180, agent: 220, condition: 176, approval: 150, output: 150, text: 96, note: 160, shape: 140 };

export function workflowNodeWidthBounds(kind: string): { min: number; max: number } {
  if (kind === "trigger") return { min: 240, max: 480 };
  if (kind === "condition") return { min: 260, max: 560 };
  if (kind === "note") return { min: 160, max: 480 };
  return { min: 200, max: 640 };
}

export function workflowNodeWidth(node: JsonObject): number {
  const kind = typeof node.kind === "string" ? node.kind : "";
  const stored = object(node.size).width;
  return typeof stored === "number" && Number.isFinite(stored) && stored >= 0 ? stored : defaultWidths[kind] ?? 280;
}

export function workflowNodeSize(node: JsonObject, width: number): JsonObject {
  const size = object(node.size);
  const storedHeight = size.height;
  const height = typeof storedHeight === "number" && Number.isFinite(storedHeight) && storedHeight >= 0
    ? storedHeight : defaultHeights[typeof node.kind === "string" ? node.kind : ""] ?? 150;
  return { ...size, width, height };
}

export function normalizeWorkflowNodeWidth(kind: string, raw: string): number | null {
  const value = raw.trim();
  if (!/^\d{1,4}$/.test(value)) return null;
  const requested = Number(value);
  if (!Number.isSafeInteger(requested)) return null;
  const bounds = workflowNodeWidthBounds(kind);
  return Math.min(bounds.max, Math.max(bounds.min, requested));
}

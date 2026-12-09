import { array, object, type JsonObject } from "../contracts";

export function botSupportsTeamManagement(bots: JsonObject[]): boolean {
  return bots.some(bot => typeof bot.manageTeam === "boolean");
}

export type CompactionSizes = { min: number; max: number; step: number; presets: number[] };

export function hasCuratedAgent(backend: JsonObject): boolean {
  return backend.curated === true;
}

export function fastModeVisible(saved: JsonObject, draft: JsonObject, catalog: JsonObject): boolean {
  if (saved.kind === "group" || draft.backend === "custom") return false;
  return catalog.fastMode === true || draft.fastMode === true
    || saved.backend === draft.backend && saved.fastModeSupport !== "unsupported";
}

export function fastModeRefusal(saved: JsonObject, draft: JsonObject): string | null {
  if (saved.fastMode !== true || saved.fastModeSupport !== "refused") return null;
  const issue = typeof saved.fastModeIssue === "string" ? saved.fastModeIssue : "not available";
  return `The agent turned it off: ${issue}. Switch it off and on to try again.`;
}

export function botCompactionSizes(value: unknown): CompactionSizes | null {
  if (value === null || value === undefined || typeof value !== "object" || Array.isArray(value)) return null;
  const sizes = object(value);
  if (Object.keys(sizes).length !== 4 || !["min", "max", "step", "presets"].every(key => Object.prototype.hasOwnProperty.call(sizes, key))) return null;
  const { min, max, step, presets } = sizes;
  if (![min, max, step].every(number => typeof number === "number" && Number.isSafeInteger(number) && number > 0)
    || (max as number) < (min as number) || !Array.isArray(presets) || presets.length > 100) return null;
  let previous = (min as number) - 1;
  for (const preset of presets) {
    if (typeof preset !== "number" || !Number.isSafeInteger(preset) || preset < (min as number) || preset > (max as number) || preset <= previous) return null;
    previous = preset;
  }
  return { min: min as number, max: max as number, step: step as number, presets: array(presets).filter((item): item is number => typeof item === "number") };
}

export function fitCompactionSize(sizes: CompactionSizes, tokens: number): number {
  const rounded = Math.floor((tokens + sizes.step / 2) / sizes.step) * sizes.step;
  return Math.min(Math.max(rounded, sizes.min), sizes.max);
}

export function parseCompactionSize(text: string): number | null {
  const value = Number(text.trim().replace(/k$/i, ""));
  if (!text.trim() || !Number.isFinite(value) || value <= 0 || !Number.isSafeInteger(Math.round(value * 1000))) return null;
  return Math.round(value * 1000);
}

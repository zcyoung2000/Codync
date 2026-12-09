import type { JsonObject } from "../contracts";

export function botCompaction(saved: JsonObject, draft: JsonObject) {
  const supported = saved.compaction === "off" || saved.compaction === "early"
    || (typeof saved.compaction === "number" && Number.isSafeInteger(saved.compaction) && saved.compaction > 0);
  if (!supported) return null;
  const selected = draft.compaction ?? saved.compaction;
  const value = typeof selected === "number" ? `tokens:${selected}` : String(selected);
  const choices: { value: string; title: string; disabled?: boolean }[] = [
    { value: "off", title: "自动（默认）" },
    { value: "early", title: "提前" },
    { value: "nearLimit", title: "接近上限（尚未支持）", disabled: true },
  ];
  if (!choices.some(choice => choice.value === value)) {
    choices.unshift({ value, title: typeof selected === "number" ? `${Math.round(selected / 1000)}K（当前设置）` : `${String(selected)}（保留当前值）`, disabled: true });
  }
  return { value, choices };
}

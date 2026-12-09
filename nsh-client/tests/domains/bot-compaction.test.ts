import { expect, test } from "nsh/test";
import { botCompaction } from "../../src/features/bots/compaction";

test("Compaction requires a supported saved projection rather than a draft default", () => {
  for (const compaction of [null, true, "unknown", 0, -1, 1.5]) {
    expect(botCompaction({ compaction }, { compaction: "early" })).toBe(null);
  }
  expect(botCompaction({}, { compaction: "off" })).toBe(null);
  expect(botCompaction({ compaction: "off" }, {})?.value).toBe("off");
  expect(botCompaction({ compaction: "early" }, { compaction: "off" })?.value).toBe("off");
  const nearLimit = botCompaction({ compaction: "nearLimit" }, { compaction: "nearLimit" });
  expect(nearLimit?.value).toBe("nearLimit");
  expect(nearLimit?.choices.find(choice => choice.value === "nearLimit")?.disabled).toBe(undefined);
});

test("Compaction preserves an existing threshold without inventing editable sizes", () => {
  const draft = { compaction: 125000 };
  const picker = botCompaction({ compaction: 125000 }, draft);
  expect(picker?.value).toBe("tokens:125000");
  expect(picker?.choices).toEqual([
    { value: "tokens:125000", title: "125K（当前设置）", disabled: true },
    { value: "off", title: "自动（默认）" },
    { value: "early", title: "提前" },
    { value: "nearLimit", title: "接近上限" },
  ]);
  expect(draft).toEqual({ compaction: 125000 });
});

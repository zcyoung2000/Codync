import { expect, test } from "nsh/test";
import { searchPalette, type SearchPaletteItem } from "../../src/features/search/model";

const item = (key: string, title: string, words: string[]): SearchPaletteItem => ({ key, title, subtitle: "", words, pick: () => {} });

test("search palette matches case-insensitively, trims queries and preserves source order", () => {
  const items = [item("a", "Research", ["Research", "agent"]), item("b", "Writing", ["Writing", "Assistant"])];
  expect(searchPalette(items, "  AGENT ").items.map(row => row.key)).toEqual(["a"]);
  expect(searchPalette(items, "").items.map(row => row.key)).toEqual(["a", "b"]);
});

test("search palette bounds visible results and reports that matches were truncated", () => {
  const items = Array.from({ length: 104 }, (_, index) => item(String(index), `Bot ${index}`, ["bot"]));
  const result = searchPalette(items, "bot");
  expect(result.items.length).toBe(100);
  expect(result.total).toBe(104);
  expect(result.limited).toBe(true);
});

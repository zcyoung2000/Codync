import { expect, test } from "nsh/test";
import { GraphHistory } from "../../src/features/workflows/history";

test("graph undo and redo restore immutable drafts and new edits discard the redo branch", () => {
  const history = new GraphHistory();
  const original = { nodes: [{ id: "a", fields: { text: "original" } }], edges: [] };
  const edited = { nodes: [{ id: "a", fields: { text: "edited" } }], edges: [] };
  history.record(original, edited);
  original.nodes[0].fields.text = "later mutation";
  expect(history.undo(edited)?.nodes).toEqual([{ id: "a", fields: { text: "original" } }]);
  expect(history.canRedo()).toBe(true);
  expect(history.redo(original)).toEqual(edited);
  history.undo(edited);
  history.record(original, { nodes: [], edges: [] });
  expect(history.canRedo()).toBe(false);
});

test("graph history is bounded and clears on canonical revision replacement", () => {
  const history = new GraphHistory();
  for (let version = 0; version < 100; version++) history.record({ version }, { version: version + 1 });
  let count = 0;
  while (history.undo({ version: 100 })) count++;
  expect(count).toBe(16);
  history.clear();
  expect(history.canUndo()).toBe(false);
  expect(history.canRedo()).toBe(false);
});

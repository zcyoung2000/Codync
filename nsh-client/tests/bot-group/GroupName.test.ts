import { expect, test } from "nsh/test";
import { defaultGroupName } from "../../src/features/bots/group-name";

test("group name defaults to selected member names in selection order", () => {
  expect(defaultGroupName(["bot-b", "bot-a"], [
    { id: "bot-a", name: "Research" },
    { id: "bot-b", name: "Writing" },
  ])).toBe("Writing, Research");
});

test("group name uses only one unambiguous roster name per selected member", () => {
  expect(defaultGroupName(["bot-a", "missing", "bot-b"], [
    { id: "bot-a", name: "Research" },
    { id: "bot-a", name: "Duplicate identity" },
    { id: "bot-b", name: "  " },
  ])).toBe("Research");
  expect(defaultGroupName(["missing"], [])).toBe("");
});

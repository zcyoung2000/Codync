import { expect, test } from "nsh/test";
import { botSupportsTeamManagement } from "../../src/features/bots/capabilities";

test("Bot team-management support comes from an explicit roster boolean", () => {
  expect(botSupportsTeamManagement([])).toBe(false);
  expect(botSupportsTeamManagement([{ id: "legacy", manageTeam: null }, { id: "missing" }])).toBe(false);
  expect(botSupportsTeamManagement([{ id: "enabled", manageTeam: true }])).toBe(true);
  expect(botSupportsTeamManagement([{ id: "disabled", manageTeam: false }])).toBe(true);
});

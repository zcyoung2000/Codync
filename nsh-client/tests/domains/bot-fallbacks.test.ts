import { expect, test } from "nsh/test";
import { addBotFallback, botFallbackChoices, moveBotFallback, removeBotFallback } from "../../src/features/bots/fallbacks";

const hello = { backends: [
  { id: "missing", name: "Missing", available: false },
  { id: "claude", name: "Claude", available: true, loginProfiles: [{ id: "work", name: "Work", signedIn: true }, { id: "old", signedIn: false }] },
  { id: "codex", name: "Codex", available: true },
] };

test("Fallback addition prefers an available agent and excludes the main and taken logins", () => {
  const draft = { backend: "claude", fallbacks: [] };
  const next = addBotFallback(draft, hello);
  expect(next.fallbacks).toEqual([{ backend: "claude", loginProfile: "work", model: null, modelOptions: {} }]);
  expect(addBotFallback(next, hello).fallbacks).toEqual([
    { backend: "claude", loginProfile: "work", model: null, modelOptions: {} },
    { backend: "codex", loginProfile: null, model: null, modelOptions: {} },
  ]);
  expect(draft.fallbacks).toEqual([]);
  expect(botFallbackChoices(hello, next, 1).some(choice => choice.loginProfile === "old")).toBe(false);
});

test("Fallback addition stops at three or when all logins are used, retaining existing steps", () => {
  const draft = { backend: "claude", fallbacks: [{ backend: "one" }, { backend: "two" }, { backend: "three" }] };
  expect(addBotFallback(draft, hello)).toEqual(draft);
  const none = { backend: "claude", fallbacks: [] };
  expect(addBotFallback(none, { backends: [{ id: "claude", available: true }] })).toEqual(none);
  const signedOut = { backend: "claude", fallbacks: [{ backend: "claude", loginProfile: "old", model: "preserved" }] };
  expect(botFallbackChoices(hello, signedOut, 0).some(choice => choice.loginProfile === "old")).toBe(true);
});

test("Fallback move and removal keep model options and custom commands on their original step", () => {
  const first = { backend: "custom", command: "agent --acp", model: "x", modelOptions: { effort: "high" } };
  const second = { backend: "codex", loginProfile: "work" };
  const draft = { backend: "claude", fallbacks: [first, second] };
  expect(moveBotFallback(draft, 0, 1).fallbacks).toEqual([second, first]);
  expect(removeBotFallback(draft, 1).fallbacks).toEqual([first]);
  expect(moveBotFallback(draft, 0, -1)).toEqual(draft);
  expect(draft.fallbacks).toEqual([first, second]);
});

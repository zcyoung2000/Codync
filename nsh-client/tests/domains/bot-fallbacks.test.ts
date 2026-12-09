import { expect, test } from "nsh/test";
import { object } from "../../src/features/contracts";
import { addBotFallback, botFallbackChoices, moveBotFallback, pickBotFallback, removeBotFallback } from "../../src/features/bots/fallbacks";

const hello = object({ backends: [
  { id: "missing", name: "Missing", available: false },
  { id: "claude", name: "Claude", available: true, loginProfiles: [{ id: "work", name: "Work", signedIn: true }, { id: "old", signedIn: false }] },
  { id: "codex", name: "Codex", available: true },
] });

test("Fallback addition prefers an available agent and excludes the main and taken logins", () => {
  const draft = object({ backend: "claude", fallbacks: [] });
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
  const draft = object({ backend: "claude", fallbacks: [{ backend: "one" }, { backend: "two" }, { backend: "three" }] });
  expect(addBotFallback(draft, hello)).toEqual(draft);
  const none = object({ backend: "claude", fallbacks: [] });
  expect(addBotFallback(none, object({ backends: [{ id: "claude", available: true }] }))).toEqual(none);
  const signedOut = object({ backend: "claude", fallbacks: [{ backend: "claude", loginProfile: "old", model: "preserved" }] });
  expect(botFallbackChoices(hello, signedOut, 0).some(choice => choice.loginProfile === "old")).toBe(true);
});

test("Fallback move and removal keep model options and custom commands on their original step", () => {
  const first = object({ backend: "custom", command: "agent --acp", model: "x", modelOptions: { effort: "high" } });
  const second = object({ backend: "codex", loginProfile: "work" });
  const draft = object({ backend: "claude", fallbacks: [first, second] });
  expect(moveBotFallback(draft, 0, 1).fallbacks).toEqual([second, first]);
  expect(removeBotFallback(draft, 1).fallbacks).toEqual([first]);
  expect(moveBotFallback(draft, 0, -1)).toEqual(draft);
  expect(draft.fallbacks).toEqual([first, second]);
});

test("Fallback agent round trip restores the original command and model while login changes keep settings", () => {
  const original = object({ backend: "custom", command: "agent --acp", model: "x", modelOptions: { effort: "high" } });
  const draft = object({ backend: "claude", fallbacks: [original] });
  const away = pickBotFallback(draft, hello, 0, JSON.stringify(["codex", null]), null)!;
  expect(away.step).toEqual({ backend: "codex", loginProfile: null, model: null, modelOptions: {} });
  expect(away.own).toEqual(original);
  const changed = object({ ...draft, fallbacks: [away.step] });
  expect(botFallbackChoices(hello, changed, 0, away.own).some(choice => choice.backend === "custom")).toBe(true);
  const restored = pickBotFallback(changed, hello, 0, JSON.stringify(["custom", null]), away.own)!;
  expect(restored.step).toEqual({ ...original, loginProfile: null });
  expect(restored.own).toBe(null);
  const loginFallback = object({ backend: "claude", model: "x", modelOptions: { effort: "high" } });
  const loginDraft = object({ backend: "codex", fallbacks: [loginFallback] });
  expect(pickBotFallback(loginDraft, hello, 0, JSON.stringify(["claude", "work"]), null)!.step)
    .toEqual({ ...loginFallback, loginProfile: "work" });
});

test("Fallback cached logins cannot be restored over another row or the main login", () => {
  const own = object({ backend: "claude", loginProfile: "old", model: "saved", modelOptions: { effort: "high" } });
  const draft = object({ backend: "missing", fallbacks: [{ backend: "codex" }, { backend: "claude", loginProfile: "old" }] });
  expect(botFallbackChoices(hello, draft, 0, own).some(choice => choice.backend === "claude" && choice.loginProfile === "old")).toBe(false);
  expect(pickBotFallback(draft, hello, 0, JSON.stringify(["claude", "old"]), own)).toBe(null);
  expect(pickBotFallback(draft, hello, 0, JSON.stringify(["missing", null]), own)).toBe(null);
  const changed = pickBotFallback(draft, hello, 0, JSON.stringify(["claude", "work"]), own)!;
  expect(changed.step).toEqual({ backend: "claude", loginProfile: "work", model: null, modelOptions: {} });
});

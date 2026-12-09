import { expect, test } from "nsh/test";
import { withAdvisor, withAdvisorModel } from "../../src/features/bots/advisor";

test("Advisor mode starts from the bot agent and copies its model and fallback chain", () => {
  const fallback = { backend: "codex", loginProfile: "work", model: "x", modelOptions: { effort: "high" } };
  const draft = { backend: "claude", loginProfile: "default", model: "sonnet", modelOptions: { effort: "medium" }, fallbacks: [fallback] };
  expect(withAdvisor(draft, true, {})).toEqual({
    ...draft,
    threadAgent: { backend: "claude", loginProfile: "default", model: "sonnet", modelOptions: { effort: "medium" } },
    threadFallbacks: [fallback],
  });
  expect(withAdvisor(draft, true, {})).toEqual(withAdvisor(draft, true, {}));
});

test("Advisor mode off clears thread settings and custom bots select the first available agent", () => {
  const draft = { backend: "custom", command: "agent --acp", threadAgent: { backend: "old" }, threadFallbacks: [{ backend: "old" }] };
  expect(withAdvisor(draft, false, {})).toEqual({ ...draft, threadAgent: null, threadFallbacks: [] });
  expect(withAdvisor({ ...draft, threadAgent: null }, true, { backends: [
    { id: "old", available: false }, { id: "codex", available: true },
  ] })).toEqual({ ...draft, threadAgent: { backend: "codex", loginProfile: null, model: null, modelOptions: {} }, threadFallbacks: [] });
  expect(withAdvisor({ ...draft, threadAgent: null }, true, { backends: [] })).toEqual({ ...draft, threadAgent: null });
});

test("Changing the Advisor agent clears its model while changing its model preserves other thread settings", () => {
  const threadAgent = { backend: "claude", loginProfile: "work", model: "sonnet", modelOptions: { effort: "high" } };
  const draft = { backend: "main", threadAgent, threadFallbacks: [{ backend: "codex" }] };
  const changed = withAdvisorModel(draft, { backend: "codex", loginProfile: null, model: null, modelOptions: {} });
  expect(changed).toEqual({ ...draft, threadAgent: { backend: "codex", loginProfile: null, model: null, modelOptions: {} } });
  expect(withAdvisorModel(draft, threadAgent)).toBe(draft);
});

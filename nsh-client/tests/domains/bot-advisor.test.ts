import { expect, test } from "nsh/test";
import { object } from "../../src/features/contracts";
import { advisorLoginChoices, withAdvisor, withAdvisorLogin, withAdvisorModel } from "../../src/features/bots/advisor";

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

test("Advisor login changes preserve same-agent settings and remove only the matching thread fallback", () => {
  const threadAgent = { backend: "claude", loginProfile: null, model: "sonnet", modelOptions: { effort: "high" } };
  const work = { backend: "claude", loginProfile: "work", model: "other", modelOptions: {} };
  const codex = { backend: "codex", model: "x", modelOptions: {} };
  const personal = { backend: "claude", loginProfile: "personal", model: "kept", modelOptions: {} };
  const draft = { backend: "main", model: "main-model", fallbacks: [work], threadAgent, threadFallbacks: [work, codex, personal] };
  expect(withAdvisorLogin(draft, "claude", null)).toBe(draft);
  expect(withAdvisorLogin(draft, "claude", "work")).toEqual({
    ...draft, threadAgent: { ...threadAgent, loginProfile: "work" }, threadFallbacks: [codex, personal],
  });
  expect(withAdvisorLogin(draft, "codex", null)).toEqual({
    ...draft, threadAgent: { backend: "codex", loginProfile: null, model: null, modelOptions: {} }, threadFallbacks: [work, personal],
  });
  const disabled = { ...draft, threadAgent: null, threadFallbacks: [] };
  expect(withAdvisorLogin(disabled, "codex", null)).toBe(disabled);
});

test("Advisor login choices keep the current signed-out identity without conflating named profiles with the default", () => {
  const hello = object({ backends: [{ id: "claude", loginProfiles: [
    { id: "default", name: "Work", signedIn: true },
    { id: "null", name: "Other", signedIn: true },
    { id: "old", name: "Old", signedIn: false },
    { id: "unused", signedIn: false },
  ] }] });
  expect(advisorLoginChoices(hello, { backend: "claude", loginProfile: "old" })).toEqual([
    { value: "null", title: "默认身份", loginProfile: null },
    { value: '"default"', title: "Work", loginProfile: "default" },
    { value: '"null"', title: "Other", loginProfile: "null" },
    { value: '"old"', title: "Old", loginProfile: "old" },
  ]);
  expect(advisorLoginChoices({}, { backend: "missing", loginProfile: "saved" })).toEqual([
    { value: "null", title: "默认身份", loginProfile: null },
    { value: '"saved"', title: "saved（保留当前值）", loginProfile: "saved" },
  ]);
});

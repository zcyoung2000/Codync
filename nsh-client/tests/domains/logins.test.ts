import { expect, test } from "nsh/test";
import { botAgentChoices, botLoginChoices, withBotLogin } from "../../src/features/bots/logins";
import type { JsonObject } from "../../src/features/contracts";

test("Bot agent choices always offer one custom command after Host agents", () => {
  expect(botAgentChoices({ backends: [{ id: "alpha", name: "Alpha" }, { id: "custom", name: "Custom" }, { id: "beta", name: "Beta" }] }, "custom"))
    .toEqual([{ value: "alpha", title: "Alpha" }, { value: "beta", title: "Beta" }, { value: "custom", title: "自定义命令" }]);
  expect(botAgentChoices({}, "custom")).toEqual([{ value: "custom", title: "自定义命令" }]);
  expect(botAgentChoices({}, "saved")).toEqual([{ value: "saved", title: "saved（保留当前值）" }, { value: "custom", title: "自定义命令" }]);
});

test("choosing a custom agent clears the previous login and model but retains its command draft", () => {
  expect(withBotLogin({ backend: "alpha", loginProfile: "work", model: "model", modelOptions: { effort: "high" }, mode: "plan", command: "my-agent --acp" }, "custom", null))
    .toEqual({ backend: "custom", loginProfile: null, model: null, modelOptions: {}, mode: "auto", command: "my-agent --acp" });
});

test("Bot login choices belong to the selected backend and retain only usable or current profiles", () => {
  const hello: JsonObject = { backends: [{ id: "alpha", loginProfiles: [{ id: "work", name: "Work account", signedIn: true }, { id: "expired", name: "Expired account", signedIn: false }, { id: "other", signedIn: false }] }, { id: "beta", loginProfiles: [{ id: "private", signedIn: true }] }] };
  expect(botLoginChoices(hello, { backend: "alpha", loginProfile: "expired" })).toEqual([{ value: "default", title: "默认身份" }, { value: "work", title: "Work account" }, { value: "expired", title: "Expired account" }]);
  expect(botLoginChoices(hello, { backend: "beta", loginProfile: "old" }).map(row => row.value)).toEqual(["default", "old", "private"]);
});

test("changing agent clears agent-specific model while changing only login keeps it and prunes duplicate fallback", () => {
  const draft = { backend: "alpha", loginProfile: "first", model: "chosen", modelOptions: { thinking: "high" }, mode: "plan", fallbacks: [{ backend: "alpha", loginProfile: "second" }, { backend: "beta", loginProfile: null }] };
  expect(withBotLogin(draft, "alpha", "second")).toEqual({ ...draft, loginProfile: "second", fallbacks: [{ backend: "beta", loginProfile: null }] });
  expect(withBotLogin(draft, "beta", null)).toEqual({ ...draft, backend: "beta", loginProfile: null, model: null, modelOptions: {}, mode: "auto", fallbacks: [{ backend: "alpha", loginProfile: "second" }] });
});

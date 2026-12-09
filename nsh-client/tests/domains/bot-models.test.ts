import { expect, test } from "nsh/test";
import { array, object } from "../../src/features/contracts";
import { botModels, customBotModelId, withBotModel, withBotModelOption, withCustomBotModel } from "../../src/features/bots/models";

const catalog = object({ currentModelId: "second", models: [
  { id: "auto", name: "Default model" },
  { id: "first", name: "First", options: [{ id: "reasoning", name: "Effort", default: "medium", values: [{ id: "low", name: "Low" }, { id: "medium", name: "Medium" }, { id: "high", name: "High" }] }] },
  { id: "second", name: "Second", options: [{ id: "format", name: "Format", default: "text", values: [{ id: "text", name: "Text" }, { id: "json", name: "JSON" }] }] },
] });

test("An unlisted typed model clears the old options and remains selectable without a catalog", () => {
  const draft = object({ name: "Bot", backend: "claude", command: "keep", model: "first", modelOptions: { reasoning: "high" } });
  const next = withCustomBotModel(draft, catalog, "  vendor/new-model  ");
  expect(next).toEqual({ ...draft, model: "vendor/new-model", modelOptions: {} });
  expect(botModels(next, {}).value).toBe("model:vendor/new-model");
  expect(withCustomBotModel(draft, {}, "default")).toEqual({ ...draft, model: "default", modelOptions: {} });
  expect(draft.modelOptions).toEqual({ reasoning: "high" });
});

test("Typed model choices reject listed IDs, exact labels and invalid native string budgets", () => {
  const draft = object({ model: "unlisted", modelOptions: { keep: "yes" } });
  for (const typed of ["first", "First", "unlisted", "", "  ", "bad\0id", "a".repeat(4097), "界".repeat(1366)]) {
    expect(customBotModelId(draft, catalog, typed)).toBe(null);
    expect(withCustomBotModel(draft, catalog, typed)).toBe(draft);
  }
  expect(customBotModelId(draft, catalog, "a".repeat(4096))).toBe("a".repeat(4096));
  expect(customBotModelId(draft, catalog, "FIRST")).toBe("FIRST");
});

test("Bot model choices normalize the advertised default and retain unknown IDs without changing the draft", () => {
  const draft = object({ model: "auto", modelOptions: { keep: "yes" } });
  expect(botModels(draft, catalog).value).toBe("default");
  expect(botModels(draft, catalog).options).toEqual([]);
  expect(withBotModel(draft, catalog, "default")).toEqual(draft);
  expect(botModels(object({ model: "unknown" }), catalog).choices.at(-1)).toEqual({ value: "model:unknown", title: "unknown" });
  expect(botModels(object({ model: "default" }), object({ models: [{ id: "default", name: "Literal ID" }] })).value).toBe("model:default");
  expect(draft).toEqual({ model: "auto", modelOptions: { keep: "yes" } });
});

test("Bot model changes clear old options and only read settings belonging to the chosen model", () => {
  const draft = object({ name: "Bot", model: "first", modelOptions: { reasoning: "high" } });
  expect(botModels(draft, catalog).options.map(option => option.id)).toEqual(["reasoning"]);
  const next = withBotModel(draft, catalog, "model:second");
  expect(next).toEqual({ name: "Bot", model: "second", modelOptions: {} });
  expect(botModels(next, catalog).options[0].value).toBe("value:text");
  expect(withBotModel(draft, catalog, "model:first")).toEqual(draft);
  expect(withBotModel(draft, catalog, "default")).toEqual({ name: "Bot", model: null, modelOptions: {} });
  expect(botModels(object({ model: "first" }), object({ models: [{ id: "first", name: "First" }], options: object(array(catalog.models)[1]).options })).options).toEqual([]);
});

test("Bot effort uses the agent default or middle level and picking its default removes the override", () => {
  const draft = object({ model: "first", modelOptions: { reasoning: "retired", other: "keep" } });
  const option = botModels(draft, catalog).options[0];
  expect(option.value).toBe("value:medium");
  expect(withBotModelOption(draft, option, "value:medium")).toEqual({ model: "first", modelOptions: { other: "keep" } });
  expect(withBotModelOption(draft, option, "value:high")).toEqual({ model: "first", modelOptions: { reasoning: "high", other: "keep" } });
  const noDefault = object({ models: [{ id: "first", name: "First", options: [{ id: "thinking", name: "Thinking", values: [{ id: "low" }, { id: "medium" }, { id: "high" }] }] }] });
  expect(botModels(object({ model: "first" }), noDefault).options[0].value).toBe("value:medium");
});

import { expect, test } from "nsh/test";
import { botModels, withBotModel, withBotModelOption } from "../../src/features/bots/models";

const catalog = { currentModelId: "second", models: [
  { id: "auto", name: "Default model" },
  { id: "first", name: "First", options: [{ id: "reasoning", name: "Effort", default: "medium", values: [{ id: "low", name: "Low" }, { id: "medium", name: "Medium" }, { id: "high", name: "High" }] }] },
  { id: "second", name: "Second", options: [{ id: "format", name: "Format", default: "text", values: [{ id: "text", name: "Text" }, { id: "json", name: "JSON" }] }] },
] };

test("Bot model choices normalize the advertised default and retain unknown IDs without changing the draft", () => {
  const draft = { model: "auto", modelOptions: { keep: "yes" } };
  expect(botModels(draft, catalog).value).toBe("default");
  expect(botModels(draft, catalog).options).toEqual([]);
  expect(withBotModel(draft, catalog, "default")).toEqual(draft);
  expect(botModels({ model: "unknown" }, catalog).choices.at(-1)).toEqual({ value: "model:unknown", title: "unknown" });
  expect(botModels({ model: "default" }, { models: [{ id: "default", name: "Literal ID" }] }).value).toBe("model:default");
  expect(draft).toEqual({ model: "auto", modelOptions: { keep: "yes" } });
});

test("Bot model changes clear old options and only read settings belonging to the chosen model", () => {
  const draft = { name: "Bot", model: "first", modelOptions: { reasoning: "high" } };
  expect(botModels(draft, catalog).options.map(option => option.id)).toEqual(["reasoning"]);
  const next = withBotModel(draft, catalog, "model:second");
  expect(next).toEqual({ name: "Bot", model: "second", modelOptions: {} });
  expect(botModels(next, catalog).options[0].value).toBe("value:text");
  expect(withBotModel(draft, catalog, "model:first")).toEqual(draft);
  expect(withBotModel(draft, catalog, "default")).toEqual({ name: "Bot", model: null, modelOptions: {} });
  expect(botModels({ model: "first" }, { models: [{ id: "first", name: "First" }], options: catalog.models[1].options }).options).toEqual([]);
});

test("Bot effort uses the agent default or middle level and picking its default removes the override", () => {
  const draft = { model: "first", modelOptions: { reasoning: "retired", other: "keep" } };
  const option = botModels(draft, catalog).options[0];
  expect(option.value).toBe("value:medium");
  expect(withBotModelOption(draft, option, "value:medium")).toEqual({ model: "first", modelOptions: { other: "keep" } });
  expect(withBotModelOption(draft, option, "value:high")).toEqual({ model: "first", modelOptions: { reasoning: "high", other: "keep" } });
  const noDefault = { models: [{ id: "first", name: "First", options: [{ id: "thinking", name: "Thinking", values: [{ id: "low" }, { id: "medium" }, { id: "high" }] }] }] };
  expect(botModels({ model: "first" }, noDefault).options[0].value).toBe("value:medium");
});

import { array, object, string, type JsonObject } from "../contracts";

type Choice = { value: string; title: string };
export type BotModelOption = { id: string; name: string; value: string | null; items: Choice[]; effort: boolean; defaultValue: string | null };

export function botModels(draft: JsonObject, catalog: JsonObject) {
  const models = array(catalog.models).map(object).filter(model => !!string(model.id));
  const agentDefault = models.find(model => string(model.name).toLowerCase().startsWith("default"));
  const available = models.filter(model => model !== agentDefault);
  const current = models.find(model => model.id === catalog.currentModelId);
  const selectedId = draft.model === agentDefault?.id ? "" : string(draft.model);
  const selected = models.find(model => model.id === (selectedId || agentDefault?.id || catalog.currentModelId));
  const choices: Choice[] = [{ value: "default", title: agentDefault ? string(agentDefault.name) : current ? `默认 · ${string(current.name)}` : "Agent 默认模型" },
    ...available.map(model => ({ value: `model:${string(model.id)}`, title: string(model.name, string(model.id)) }))];
  if (selectedId && !available.some(model => model.id === selectedId)) choices.push({ value: `model:${selectedId}`, title: selectedId });
  const settings = selectedId || catalog.defaultModelOptions === true ? array(selected?.options).map(object) : [];
  const effortOption = settings.find(option => /effort|reasoning|thinking/i.test(`${string(option.id)} ${string(option.name)}`));
  const options: BotModelOption[] = settings.filter(option => !!string(option.id)).map(option => {
    const id = string(option.id);
    const values = array(option.values).map(object).filter(value => typeof value.id === "string");
    const effort = option === effortOption;
    const saved = object(draft.modelOptions)[id];
    const defaultValue = typeof option.default === "string" ? option.default : null;
    const chosen = effort
      ? values.find(value => value.id === saved) ?? values.find(value => value.id === defaultValue) ?? values[Math.floor(Math.max(0, values.length - 1) / 2)]
      : null;
    const value = effort ? chosen?.id : saved ?? defaultValue ?? values[0]?.id;
    return { id, name: string(option.name, id), effort, defaultValue,
      value: typeof value === "string" ? `value:${value}` : null,
      items: values.map(item => ({ value: `value:${string(item.id)}`, title: string(item.name, string(item.id)) })) };
  }).filter(option => !option.effort || option.items.length > 1);
  return { value: selectedId ? `model:${selectedId}` : "default", choices, options };
}

export function withBotModel(draft: JsonObject, catalog: JsonObject, value: string): JsonObject {
  const picker = botModels(draft, catalog);
  if (value === picker.value || !picker.choices.some(choice => choice.value === value)) return draft;
  return { ...draft, model: value === "default" ? null : value.slice("model:".length), modelOptions: {} };
}

export function customBotModelId(draft: JsonObject, catalog: JsonObject, typed: string): string | null {
  const id = typed.trim();
  if (!id || id.includes("\0") || new TextEncoder().encode(id).length > 4096) return null;
  return botModels(draft, catalog).choices.some(choice => choice.value === `model:${id}` || choice.title === id) ? null : id;
}

export function withCustomBotModel(draft: JsonObject, catalog: JsonObject, typed: string): JsonObject {
  const id = customBotModelId(draft, catalog, typed);
  return id === null ? draft : { ...draft, model: id, modelOptions: {} };
}

export function withBotModelOption(draft: JsonObject, option: BotModelOption, value: string): JsonObject {
  if (!option.items.some(item => item.value === value)) return draft;
  const selected = value.slice("value:".length);
  const modelOptions = { ...object(draft.modelOptions) };
  if (option.effort && selected === option.defaultValue) delete modelOptions[option.id];
  else modelOptions[option.id] = selected;
  return { ...draft, modelOptions };
}

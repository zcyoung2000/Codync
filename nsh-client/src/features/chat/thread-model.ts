import { Buffer } from "buffer";
import type { AppStore } from "../../app/store";
import { array, object, string, type JsonObject } from "../contracts";

export type ThreadModel = { id: string | null; options: Record<string, string> };
export type ThreadModelContext = {
  identity: string;
  botId: string;
  taskId: string;
  threadId: string;
  title: string;
  backend: string;
  loginProfile: string | null;
  model: ThreadModel;
};

export type ThreadModelStore = Pick<AppStore, "online" | "botId" | "bots" | "snapshot" | "identity">;

function shortText(value: unknown): value is string {
  return typeof value === "string" && Buffer.byteLength(value, "utf8") <= 200 && !/[\u0000-\u001f\u007f-\u009f]/.test(value);
}

export function parseThreadModel(value: unknown): ThreadModel {
  const model = object(value);
  if (Object.keys(model).sort().join(",") !== "id,options" || model.id !== null && !shortText(model.id)
    || model.options === null || typeof model.options !== "object" || Array.isArray(model.options)) throw new Error("模型需要明确的 ID 或 null，以及字符串选项映射。");
  const entries = Object.entries(model.options);
  if (entries.length > 100 || entries.some(([key, setting]) => !key || !shortText(key) || !shortText(setting))) throw new Error("模型选项最多 100 项；名称不能为空，每个 ID、名称和值最多 200 UTF-8 字节且不能包含控制字符。");
  return { id: model.id as string | null, options: Object.fromEntries(entries) as Record<string, string> };
}

export function selectedThreadModel(store: ThreadModelStore, botId: string, taskId: string): ThreadModelContext | null {
  const selected = object(store.snapshot().selectedThread);
  if (!store.online() || store.botId() !== botId || selected.botId !== botId || selected.taskId !== taskId || !string(selected.threadId)) return null;
  const owner = store.bots().find(row => row.id === botId);
  const matches = array(object(owner?.config).work).map(object).filter(task => task.id === taskId);
  const task = matches.length === 1 ? matches[0] : null;
  if (!task || task.thread !== selected.threadId || task.talk !== true || task.source != null) return null;
  try {
    return { identity: store.identity(), botId, taskId, threadId: string(selected.threadId), title: string(task.title, "未命名工作"),
      backend: string(task.runsOn) || string(task.agent) || (object(owner?.config).plain === true ? "" : string(owner?.backend)),
      loginProfile: typeof task.loginProfile === "string" ? task.loginProfile : null, model: parseThreadModel(task.model) };
  } catch { return null; }
}

export function threadModelChoices(catalog: unknown, current: string | null): { value: string; title: string }[] {
  const seen = new Set<string>();
  const choices = [{ value: "default", title: "Agent 默认模型" }];
  for (const model of array(object(catalog).models).slice(0, 500).map(object)) {
    if (!shortText(model.id) || !model.id || seen.has(model.id)) continue;
    seen.add(model.id);
    choices.push({ value: `model:${model.id}`, title: string(model.name, model.id) });
  }
  if (current !== null && !seen.has(current)) choices.push({ value: `model:${current}`, title: `${current || "空模型 ID"}（保留当前值）` });
  choices.push({ value: "custom", title: "自定义模型 ID…" });
  return choices;
}

export function threadModelOptions(catalog: unknown, id: string | null): { id: string; name: string; values: { value: string; title: string }[]; defaultValue: string | null }[] {
  if (id === null) return [];
  const model = array(object(catalog).models).map(object).find(row => row.id === id);
  const seen = new Set<string>();
  return array(model?.options).slice(0, 100).map(object).flatMap(option => {
    if (!shortText(option.id) || !option.id || seen.has(option.id)) return [];
    seen.add(option.id);
    const values = new Map<string, { value: string; title: string }>();
    for (const item of array(option.values).slice(0, 100).map(object)) {
      if (shortText(item.id)) values.set(item.id, { value: `value:${item.id}`, title: string(item.name, item.id) });
    }
    return [{ id: option.id, name: string(option.name, option.id), values: [...values.values()], defaultValue: shortText(option.default) ? option.default : null }];
  });
}

export function threadModelRequest(context: ThreadModelContext, id: string | null, options: string): JsonObject {
  if (options.length > 64 * 1024) throw new Error("模型选项超过当前编辑预算。");
  let decoded: unknown;
  try { decoded = JSON.parse(options); } catch { throw new Error("模型选项需要有效的 JSON 字符串映射，例如 {\"effort\":\"high\"}。"); }
  const model = parseThreadModel({ id, options: decoded });
  return { botId: context.botId, taskId: context.taskId, model };
}

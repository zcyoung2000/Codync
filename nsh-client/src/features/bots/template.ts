import { object, type JsonObject } from "../contracts";

const fields = ["name", "description", "avatarColor", "avatarShape", "backend", "command", "cwd", "permission", "mode", "model", "modelOptions", "fastMode", "section", "notify", "connectors", "skills", "computer", "manageTeam", "sharedMemory", "harnessMemory", "compaction", "maxThreads", "threadWorktrees", "slowNearLimit", "projects", "worktreeMode", "sharedFolders"];

export function portableTemplate(config: JsonObject): JsonObject {
  if (config.kind === "group") throw new Error("群聊成员属于当前 Host，不能写入可移植模板。");
  const result: JsonObject = {};
  for (const key of fields) {
    if (config[key] !== undefined && (config[key] !== null || key === "maxThreads")) result[key] = config[key];
  }
  if (config.managedWorkspace === true) result.cwd = "";
  return result;
}

export function decodeTemplate(source: string): JsonObject {
  if (new TextEncoder().encode(source).length > 1024 * 1024) throw new Error("模板不能超过 1 MiB。");
  const template = portableTemplate(object(JSON.parse(source)));
  if (typeof template.name !== "string" || !template.name.trim() || typeof template.backend !== "string" || !template.backend.trim()) throw new Error("模板需要非空的 name 和 backend。");
  return template;
}

export function rebaseDraft(draft: JsonObject, previous: JsonObject, fresh: JsonObject): JsonObject {
  const next = { ...draft };
  for (const key of Object.keys(fresh)) {
    if (JSON.stringify(draft[key]) === JSON.stringify(previous[key])) next[key] = fresh[key];
  }
  return next;
}

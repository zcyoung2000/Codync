import { array, object, string, type JsonObject } from "../contracts";

export function botAgentChoices(hello: JsonObject, selected: string): { value: string; title: string }[] {
  const choices = array(hello.backends).map(object).filter(row => !!string(row.id) && row.id !== "custom")
    .map(row => ({ value: string(row.id), title: string(row.name ?? row.label ?? row.id) }));
  if (selected && selected !== "custom" && !choices.some(row => row.value === selected)) {
    choices.unshift({ value: selected, title: `${selected}（保留当前值）` });
  }
  return [...choices, { value: "custom", title: "自定义命令" }];
}

export function botLoginChoices(hello: JsonObject, draft: JsonObject): { value: string; title: string; loginProfile: string | null }[] {
  const backend = array(hello.backends).map(object).find(row => row.id === draft.backend);
  const selected = string(draft.loginProfile);
  const profiles = array(backend?.loginProfiles).map(object).filter(row => row.signedIn === true || row.id === selected);
  const choices = profiles.filter(row => !!string(row.id)).map(row => ({ value: JSON.stringify(string(row.id)), title: string(row.name) || string(row.label) || string(row.email) || string(row.id), loginProfile: string(row.id) }));
  if (selected && !choices.some(row => row.loginProfile === selected)) choices.unshift({ value: JSON.stringify(selected), title: `${selected}（保留当前值）`, loginProfile: selected });
  return [{ value: "null", title: "默认身份", loginProfile: null }, ...choices];
}

export function withBotLogin(draft: JsonObject, backend: string, loginProfile: string | null): JsonObject {
  if (draft.backend === backend && (draft.loginProfile ?? null) === loginProfile) return draft;
  const next: JsonObject = { ...draft, backend, loginProfile };
  if (draft.fallbacks !== undefined) next.fallbacks = array(draft.fallbacks).filter(raw => { const row = object(raw); return row.backend !== backend || (row.loginProfile ?? null) !== loginProfile; });
  if (draft.backend !== backend) {
    next.model = null;
    next.modelOptions = {};
    next.mode = draft.mode ? "auto" : draft.mode ?? null;
  }
  return next;
}

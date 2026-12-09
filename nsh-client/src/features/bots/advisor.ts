import { array, object, string, type JsonObject } from "../contracts";

export function withAdvisor(draft: JsonObject, enabled: boolean, hello: JsonObject): JsonObject {
  if (!enabled) return { ...draft, threadAgent: null, threadFallbacks: [] };
  if (draft.threadAgent) return draft;
  if (draft.backend !== "custom") {
    const agent: JsonObject = { backend: draft.backend, loginProfile: draft.loginProfile ?? null, model: draft.model ?? null, modelOptions: object(draft.modelOptions) };
    return { ...draft, threadAgent: agent, threadFallbacks: array(draft.fallbacks) };
  }
  const backends = array(hello.backends).map(object);
  const first = backends.find(backend => backend.available === true) ?? backends[0];
  if (!first || !string(first.id)) return draft;
  const threadAgent: JsonObject = { backend: first.id, loginProfile: null, model: null, modelOptions: {} };
  return { ...draft, threadAgent, threadFallbacks: [] };
}

export function withAdvisorModel(draft: JsonObject, next: JsonObject): JsonObject {
  if (!draft.threadAgent || next === draft.threadAgent) return draft;
  return { ...draft, threadAgent: next };
}

export function advisorLoginChoices(hello: JsonObject, agent: JsonObject): { value: string; title: string; loginProfile: string | null }[] {
  const backend = array(hello.backends).map(object).find(row => row.id === agent.backend);
  const selected = string(agent.loginProfile) || null;
  const profiles = array(backend?.loginProfiles).map(object).filter(row => string(row.id) && (row.signedIn === true || row.id === selected));
  const choices = profiles.map(profile => ({ value: JSON.stringify(profile.id), title: string(profile.name, string(profile.id)), loginProfile: string(profile.id) }));
  if (selected && !profiles.some(profile => profile.id === selected)) {
    choices.unshift({ value: JSON.stringify(selected), title: `${selected}（保留当前值）`, loginProfile: selected });
  }
  return [{ value: "null", title: "默认身份", loginProfile: null }, ...choices];
}

export function withAdvisorLogin(draft: JsonObject, backend: string, loginProfile: string | null): JsonObject {
  if (!draft.threadAgent) return draft;
  const current = object(draft.threadAgent);
  if (current.backend === backend && (current.loginProfile ?? null) === loginProfile) return draft;
  const threadAgent: JsonObject = current.backend === backend ? { ...current, loginProfile } : { backend, loginProfile, model: null, modelOptions: {} };
  const next: JsonObject = { ...draft, threadAgent };
  if (draft.threadFallbacks !== undefined) next.threadFallbacks = array(draft.threadFallbacks).filter(raw => {
    const row = object(raw);
    return row.backend !== backend || (row.loginProfile ?? null) !== loginProfile;
  });
  return next;
}

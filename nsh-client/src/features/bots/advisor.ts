import { array, object, string, type JsonObject } from "../contracts";

export function withAdvisor(draft: JsonObject, enabled: boolean, hello: JsonObject): JsonObject {
  if (!enabled) return { ...draft, threadAgent: null, threadFallbacks: [] };
  if (draft.threadAgent) return draft;
  if (draft.backend !== "custom") {
    const agent = { backend: draft.backend, loginProfile: draft.loginProfile ?? null, model: draft.model ?? null, modelOptions: object(draft.modelOptions) };
    return { ...draft, threadAgent: agent, threadFallbacks: array(draft.fallbacks) };
  }
  const backends = array(hello.backends).map(object);
  const first = backends.find(backend => backend.available === true) ?? backends[0];
  if (!first || !string(first.id)) return draft;
  return { ...draft, threadAgent: { backend: first.id, loginProfile: null, model: null, modelOptions: {} }, threadFallbacks: [] };
}

export function withAdvisorModel(draft: JsonObject, next: JsonObject): JsonObject {
  if (!draft.threadAgent || next === draft.threadAgent) return draft;
  return { ...draft, threadAgent: next };
}

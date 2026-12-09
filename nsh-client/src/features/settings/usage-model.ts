import { array, object, string, type Json, type JsonObject } from "../contracts";

export function createUsageProviderList() {
  const seen = new Map<string, JsonObject>();
  return (value: Json): JsonObject[] => {
    if (value === null) {
      seen.clear();
      return [];
    }
    const usage = object(value);
    const current = new Set<string>();
    for (const provider of array(usage.providers).map(object)) {
      const id = string(provider.id);
      seen.set(id, provider);
      current.add(id);
    }
    const services = array(usage.services).map(object);
    const rank = (id: string) => {
      const index = services.findIndex(service => service.id === id);
      return index < 0 ? Number.MAX_SAFE_INTEGER : index;
    };
    return [...seen.values()]
      .filter(provider => current.has(string(provider.id)))
      .sort((first, second) => rank(string(first.id)) - rank(string(second.id)));
  };
}

export function usageHasNoReading(service: JsonObject, usage: JsonObject): boolean {
  if (service.shown !== true) return false;
  return !array(usage.providers).map(object).some(provider => string(provider.id) === string(service.id)
    && (array(provider.windows).length > 0 || array(provider.loginProfiles).map(object).some(login => array(login.windows).length > 0)));
}

export function usageWindowTitle(window: JsonObject): string {
  const label = string(window.label, string(window.name ?? window.title ?? window.id));
  if (label === "5-hour") return "会话";
  return label.split(" · ")[1] ?? label;
}

export function usageOutOfDate(login: JsonObject): boolean {
  return typeof login.failedAt === "number" && Number.isFinite(login.failedAt) && array(login.windows).length > 0;
}

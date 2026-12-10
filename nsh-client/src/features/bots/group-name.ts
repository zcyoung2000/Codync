import { string, type JsonObject } from "../contracts";

export function defaultGroupName(memberIds: readonly string[], bots: readonly JsonObject[]): string {
  const byId = new Map<string, JsonObject>();
  for (const bot of bots) {
    const id = string(bot.id);
    if (id && !byId.has(id)) byId.set(id, bot);
  }
  return memberIds.map(id => string(byId.get(id)?.name).trim()).filter(Boolean).join(", ");
}

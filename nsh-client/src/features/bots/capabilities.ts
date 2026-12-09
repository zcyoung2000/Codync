import type { JsonObject } from "../contracts";

export function botSupportsTeamManagement(bots: JsonObject[]): boolean {
  return bots.some(bot => typeof bot.manageTeam === "boolean");
}

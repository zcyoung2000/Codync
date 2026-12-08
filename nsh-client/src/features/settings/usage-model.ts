import { array, string, type JsonObject } from "../contracts";

export function usageWindowTitle(window: JsonObject): string {
  const label = string(window.label, string(window.name ?? window.title ?? window.id));
  if (label === "5-hour") return "会话";
  return label.split(" · ")[1] ?? label;
}

export function usageOutOfDate(login: JsonObject): boolean {
  return typeof login.failedAt === "number" && Number.isFinite(login.failedAt) && array(login.windows).length > 0;
}

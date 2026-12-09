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

const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

export function usageResetLine(window: JsonObject, language: "zh" | "en", timeZone: string, now = new Date()): string | null {
  const resetsAt = window.resetsAt;
  const date = typeof resetsAt === "number" && Number.isFinite(resetsAt) && resetsAt !== 0
    ? new Date(resetsAt)
    : string(window.resetsText) ? parseUsageReset(string(window.resetsText), now, timeZone) : null;
  if (date && Number.isFinite(date.getTime())) {
    const seconds = Math.max(0, (date.getTime() - now.getTime()) / 1000);
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    const duration = hours >= 48 ? `${Math.floor(hours / 24)}d`
      : hours > 0 ? `${hours}h ${minutes}m`
        : `${minutes}m`;
    const spoken = hours >= 48 ? `${Math.floor(hours / 24)}天`
      : `${hours > 0 ? `${hours}小时` : ""}${minutes > 0 ? `${minutes}分` : hours > 0 ? "" : "0分"}`;
    return language === "zh" ? `${spoken}后重置` : `resets in ${duration}`;
  }
  const resetsText = string(window.resetsText);
  if (!resetsText) return null;
  const text = resetsText.replace(/ \(.*\)$/, "");
  return language === "zh" ? `重置于 ${text}` : `resets ${text}`;
}

function parseUsageReset(text: string, now: Date, timeZone: string): Date | null {
  const match = /^(?:(\w{3}) (\d{1,2}) at )?(\d{1,2})(?::(\d{2}))?(am|pm)(?: \(([^)]+)\))?$/.exec(text);
  if (!match) return null;
  const zone = match[6] ?? timeZone;
  const current = zonedDateParts(now, zone);
  let month = current.month;
  let day = current.day;
  if (match[1]) {
    const monthIndex = months.indexOf(match[1]);
    if (monthIndex < 0) return null;
    month = monthIndex + 1;
    day = Number(match[2]);
  }
  const hour = Number(match[3]) % 12 + (match[5] === "pm" ? 12 : 0);
  const minute = Number(match[4] ?? 0);
  const at = (year: number, selectedMonth: number, selectedDay: number) => zonedDate(year, selectedMonth, selectedDay, hour, minute, zone);
  let date = at(current.year, month, day);
  if (date.getTime() < now.getTime() - 86_400_000 || (!match[1] && date < now)) {
    date = match[1] ? at(current.year + 1, month, day) : new Date(date.getTime() + 86_400_000);
  }
  return date;
}

function zonedDateParts(date: Date, timeZone?: string) {
  try {
    const parts = Object.fromEntries(new Intl.DateTimeFormat("en-US", { timeZone, year: "numeric", month: "numeric", day: "numeric" }).formatToParts(date).map(part => [part.type, part.value]));
    return { year: Number(parts.year), month: Number(parts.month), day: Number(parts.day) };
  } catch {
    return { year: date.getFullYear(), month: date.getMonth() + 1, day: date.getDate() };
  }
}

function zonedDate(year: number, month: number, day: number, hour: number, minute: number, timeZone?: string): Date {
  const guess = Date.UTC(year, month - 1, day, hour, minute);
  try {
    const parts = Object.fromEntries(new Intl.DateTimeFormat("en-US", { timeZone, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric" }).formatToParts(new Date(guess)).map(part => [part.type, part.value]));
    const inZone = Date.UTC(Number(parts.year), Number(parts.month) - 1, Number(parts.day), Number(parts.hour), Number(parts.minute));
    return new Date(guess - (inZone - guess));
  } catch {
    return new Date(year, month - 1, day, hour, minute);
  }
}

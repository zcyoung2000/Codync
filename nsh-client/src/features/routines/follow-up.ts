export function followUpLine(at: number, locale: string, timeZone: string, now = Date.now(), language: "zh" | "en" = "zh"): string {
  if (at <= now) return language === "zh" ? "即将跟进" : "Follow-up due now";
  const due = new Date(at);
  const current = new Date(now);
  const sameDay = due.toLocaleDateString(locale, { timeZone }) === current.toLocaleDateString(locale, { timeZone });
  const time = sameDay
    ? due.toLocaleTimeString(locale, { timeZone, timeStyle: "short" })
    : due.toLocaleString(locale, { timeZone, dateStyle: "medium", timeStyle: "short" });
  return language === "zh" ? `${time} 跟进` : `Follow-up at ${time}`;
}

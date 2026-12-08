import { setColorScheme, signal, Storage } from "nsh";

type Preferences = { appearance: "system" | "light" | "dark"; language: "zh" | "en"; textSize: "standard" | "large"; groupBots: boolean; notifyReplies: boolean; activityWindow: boolean; foldedThreadSections: string[]; threadFilter: "all" | "active" | "needsYou" | "ended"; threadGrouping: "folder" | "bot" | "computer" | "none"; threadOrder: "status" | "created"; threadActive: boolean };
const defaults: Preferences = { appearance: "system", language: "zh", textSize: "standard", groupBots: true, notifyReplies: false, activityWindow: false, foldedThreadSections: [], threadFilter: "all", threadGrouping: "bot", threadOrder: "status", threadActive: false };

export type PreferencesStorage = Pick<typeof Storage, "getItem" | "setItem">;

function restorePreferences(saved: string | null): Preferences {
  if (saved === null) return { ...defaults };
  const parsed: unknown = JSON.parse(saved);
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) throw new Error("偏好数据格式无效。");
  const row = parsed as Record<string, unknown>;
  const allowed: Record<keyof Preferences, readonly unknown[]> = {
    appearance: ["system", "light", "dark"], language: ["zh", "en"], textSize: ["standard", "large"],
    groupBots: [true, false], notifyReplies: [true, false], activityWindow: [true, false],
    foldedThreadSections: [],
    threadFilter: ["all", "active", "needsYou", "ended"], threadGrouping: ["folder", "bot", "computer", "none"], threadOrder: ["status", "created"], threadActive: [true, false],
  };
  const restored: Record<string, unknown> = {};
  for (const key of Object.keys(defaults) as (keyof Preferences)[]) {
    if (row[key] === undefined) continue;
    const valid = key === "foldedThreadSections"
      ? Array.isArray(row[key]) && row[key].length <= 500 && row[key].every(section => typeof section === "string" && section.length <= 16 * 1024)
      : allowed[key].includes(row[key]);
    if (!valid) throw new Error("已保存偏好的字段无效。");
    restored[key] = row[key];
  }
  return { ...defaults, ...restored };
}

export function createPreferences(storage: PreferencesStorage = Storage, appearance: typeof setColorScheme = setColorScheme) {
  const value = signal<Preferences>(defaults);
  const error = signal("");
  let revision = 0;
  let alive = true;
  let restored = false;
  let readFailed = false;
  let pending: Partial<Preferences> = {};
  let writing = Promise.resolve();
  const save = (next: Preferences, capturedRevision: number) => {
    writing = writing.then(async () => {
      if (!alive) return;
      await storage.setItem("codync.preferences.v1", JSON.stringify(next));
      if (alive && capturedRevision === revision) error.set("");
    }).catch(() => { if (alive) error.set("偏好保存结果未确认；更改保留在本窗口，没有自动重试。"); });
  };
  void storage.getItem("codync.preferences.v1").then(saved => {
    if (!alive) return;
    const original = restorePreferences(saved);
    const next = { ...original, ...pending };
    value.set(next); appearance(next.appearance);
    restored = true;
    if (Object.keys(pending).length) { error.set("本机偏好正在保存；结果尚未确认。"); save(next, revision); }
    else error.set("");
    pending = {};
  }).catch(() => {
    if (!alive) return;
    readFailed = true;
    error.set("本机偏好无法读取，已暂停保存以保留原记录；更改仅保留在本窗口。解决存储问题后重新打开应用。");
  });
  const update = (patch: Partial<Preferences>) => {
    if (!alive) return;
    revision++;
    const next = { ...value(), ...patch };
    value.set(next); appearance(next.appearance);
    if (!restored) {
      pending = { ...pending, ...patch };
      if (!readFailed) error.set("本机偏好仍在读取；当前更改尚未保存。");
      return;
    }
    error.set("本机偏好正在保存；结果尚未确认。");
    save(next, revision);
  };
  return { value: () => value(), error: () => error(), update, close: () => { alive = false; } };
}

export type AppPreferences = ReturnType<typeof createPreferences>;

import { setColorScheme, signal, Storage } from "nsh";

type Preferences = { appearance: "system" | "light" | "dark"; language: "zh" | "en"; textSize: "standard" | "large"; groupBots: boolean; notifyReplies: boolean; activityWindow: boolean };
const defaults: Preferences = { appearance: "system", language: "zh", textSize: "standard", groupBots: true, notifyReplies: false, activityWindow: false };

export function createPreferences() {
  const value = signal<Preferences>(defaults);
  const error = signal("");
  let revision = 0;
  let alive = true;
  const initial = revision;
  void Storage.getItem("codync.preferences.v1").then(saved => {
    if (!alive || revision !== initial || !saved) return;
    try {
      const parsed = JSON.parse(saved);
      const next: Preferences = {
        appearance: ["system", "light", "dark"].includes(parsed.appearance) ? parsed.appearance : defaults.appearance,
        language: parsed.language === "en" ? "en" : "zh",
        textSize: parsed.textSize === "large" ? "large" : "standard",
        groupBots: typeof parsed.groupBots === "boolean" ? parsed.groupBots : true,
        notifyReplies: parsed.notifyReplies === true,
        activityWindow: parsed.activityWindow === true,
      };
      value.set(next); setColorScheme(next.appearance);
    } catch { error.set("本机偏好无法读取，已使用默认设置。"); }
  }).catch(() => { if (alive) error.set("本机偏好读取失败。"); });
  let writing = Promise.resolve();
  const update = (patch: Partial<Preferences>) => {
    revision++;
    const next = { ...value(), ...patch };
    value.set(next); setColorScheme(next.appearance);
    writing = writing.then(async () => {
      await Storage.setItem("codync.preferences.v1", JSON.stringify(next));
      if (alive) error.set("");
    }).catch(() => { if (alive) error.set("偏好尚未保存到本机。"); });
  };
  return { value: () => value(), error: () => error(), update, close: () => { alive = false; } };
}

export type AppPreferences = ReturnType<typeof createPreferences>;

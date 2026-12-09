import { cleanup, effect, Notifications } from "nsh";
import { Application, Menu, Tray, Window } from "nsh/desktop";
import { array, number, object, string } from "../features/contracts";
import { createWorkQueue } from "../features/chat/work-queue";
import type { AppPreferences } from "./preferences";
import type { AppPage, AppStore } from "./store";
import { trayWorkTargets } from "./tray-work";

const icon = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="M5 3h14a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H9l-6 4V6a3 3 0 0 1 2-3zm2 5v2h10V8H7zm0 5v2h7v-2H7z"/></svg>')}`;

export function installDesktop(store: AppStore, preferences: AppPreferences) {
  let alive = true;
  const seen = new Map<string, number>();
  const workQueue = createWorkQueue(store);
  const show = (page?: AppPage, botId?: string) => {
    if (botId && store.bots().some(bot => bot.id === botId)) void store.select(botId);
    if (page) store.page.set(page);
    Window.get("main")?.focus();
  };
  effect(() => {
    const bots = store.bots();
    const workTargets = trayWorkTargets(store.snapshot());
    const unread = bots.reduce((total, bot) => total + Math.max(0, number(bot.unread)), 0);
    Tray.set({ icon, tooltip: `Codync · ${store.online() ? "Host 已连接" : "Host 未连接"}${unread ? ` · ${unread} 条未读` : ""}`, onClick: () => show(), menu: [
      { label: "打开 Codync", onSelect: () => show() },
      ...bots.slice(0, 12).map(bot => {
        const botId = string(bot.id);
        const targets = workTargets.filter(target => target.botId === botId);
        const submenu = [
          { label: "打开聊天", onSelect: () => show("bots", botId) },
          ...(targets.length ? [{ type: "separator" as const }] : []),
          ...targets.slice(0, 5).map(target => ({
            label: `停止队列：${target.title}`,
            destructive: true,
            onSelect: () => {
              const ticket = workQueue.capture("stopWork", target.botId, target.taskId);
              if (!ticket) { store.notify("任务状态已变化或 Host 未就绪；请在 Threads 页面重新确认。"); return; }
              void workQueue.run("stopWork", ticket, "从系统托盘停止队列任务");
            },
          })),
          ...(targets.length > 5 ? [{ label: "还有队列任务；请在 Threads 页面管理。", disabled: true }] : []),
        ];
        return { label: `${string(bot.name)}${number(bot.unread) > 0 ? ` (${bot.unread})` : ""}`, submenu };
      }),
      { type: "separator" }, { label: "设置…", onSelect: () => show("settings") }, { role: "quit" },
    ] });
  });
  Menu.setApplicationMenu([
    { label: "File", submenu: [{ label: "打开 Codync", shortcut: "mod+1", onSelect: () => show("bots") }, { label: "刷新 Host", shortcut: "mod+r", onSelect: () => void store.refresh() }] },
    { label: "View", submenu: [{ label: "Threads", shortcut: "mod+2", onSelect: () => show("threads") }, { label: "Settings…", shortcut: "mod+,", onSelect: () => show("settings") }, { role: "toggleFullScreen" }] },
  ]);
  const off = Notifications.on("press", press => {
    if (!press.id.startsWith("codync:reply:")) return;
    try { show("bots", decodeURIComponent(press.id.slice("codync:reply:".length))); } catch {}
  });
  effect(() => {
    const enabled = preferences.value().notifyReplies;
    const rows = array(store.snapshot().messages).map(object);
    const selected = store.botId();
    if (!selected || !store.online() || object(store.snapshot().history).initialLoading === true) return;
    const historyKey = `${selected}/${string(store.snapshot().historyGeneration)}`;
    const finals = rows.filter(row => row.kind === "agent" && object(row.data).final === true && object(row.data).removed !== true && object(row.data).author === row.botId);
    const last = finals.reduce((latest, row) => Math.max(latest, number(row.seq, -1)), -1);
    const previous = seen.get(historyKey);
    if (seen.size >= 512 && !seen.has(historyKey)) seen.delete(seen.keys().next().value!);
    seen.set(historyKey, Math.max(previous ?? -1, last));
    if (!enabled || previous === undefined || last <= previous || Window.get("main")?.state()?.focused) return;
    const reply = finals.find(row => row.seq === last);
    void Notifications.permission().then(permission => {
      if (alive && permission === "granted" && preferences.value().notifyReplies) return Notifications.show({ id: `codync:reply:${encodeURIComponent(selected)}`, title: string(store.bots().find(bot => bot.id === selected)?.name, "Codync"), body: string(reply?.text).slice(0, 240) });
    }).catch(error => { if (alive) store.notify(String(error)); });
  });
  const quit = Application.on("quit", () => store.close());
  cleanup(() => { alive = false; workQueue.close(); off(); quit(); Tray.set(null); Menu.setApplicationMenu(null); });
}

import { object, string, type JsonObject } from "../features/contracts";
import { workQueueContext, workQueueEligible } from "../features/chat/work-queue";

export type TrayWorkTarget = { botId: string; taskId: string; title: string };

export function trayWorkTargets(snapshot: JsonObject): TrayWorkTarget[] {
  const truncated = object(snapshot.truncated);
  if (truncated.bots === true || truncated.budget === true || !Array.isArray(snapshot.bots)) return [];
  const bots = snapshot.bots.map(object);
  const ids = bots.map(bot => string(bot.id)).filter(Boolean);
  if (new Set(ids).size !== ids.length) return [];
  return bots.flatMap(bot => {
    const botId = string(bot.id);
    if (!botId || bot.truncated === true) return [];
    const config = object(bot.config);
    if (config.workTruncated === true) return [];
    const work = config.work;
    if (!Array.isArray(work)) return [];
    const tasks = work.map(object);
    const taskIds = tasks.map(task => string(task.id)).filter(Boolean);
    if (taskIds.length !== tasks.length || new Set(taskIds).size !== taskIds.length) return [];
    return tasks.flatMap(task => {
      const taskId = string(task.id);
      if (!taskId || !["working", "needsYou"].includes(string(task.status))) return [];
      const context = workQueueContext(snapshot, botId, taskId);
      if (!context || !workQueueEligible("stopWork", context)) return [];
      return [{ botId, taskId, title: string(task.title, taskId).slice(0, 120) }];
    });
  });
}

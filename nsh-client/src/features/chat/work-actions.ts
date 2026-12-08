import { array, object, string, type JsonObject } from "../contracts";

const droppableStatuses = new Set(["waiting", "done", "failed", "stopped"]);

export function droppableWork(snapshot: JsonObject, botId: string, taskId: string): JsonObject | null {
  const truncated = object(snapshot.truncated);
  if (truncated.bots === true || truncated.budget === true || !Array.isArray(snapshot.bots)) return null;
  const bots = array(snapshot.bots).map(object).filter(row => row.id === botId && row.truncated !== true);
  if (bots.length !== 1) return null;
  const work = array(object(bots[0].config).work).map(object).filter(task => task.id === taskId);
  if (work.length !== 1 || !droppableStatuses.has(string(work[0].status))) return null;
  return work[0];
}

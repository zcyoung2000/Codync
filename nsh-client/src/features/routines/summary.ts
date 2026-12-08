import { array, object, string, type Json, type JsonObject } from "../contracts";

function runLabel(run: JsonObject, now: number): string {
  const status = string(run.status);
  switch (status) {
    case "pending": {
      const notBefore = typeof run.notBefore === "number" ? run.notBefore : null;
      if (notBefore && notBefore > now) return `将在 ${new Date(notBefore).toLocaleTimeString(undefined, { timeStyle: "short" })} 重试`;
      return notBefore ? "正在重试" : "排队中";
    }
    case "starting": return "正在启动";
    case "running": return "正在运行";
    case "recovering": return "重启后正在恢复";
    case "failed": return "失败";
    case "interrupted": return "中断";
    default: return status.charAt(0).toUpperCase() + status.slice(1);
  }
}

export function routineSummary(routine: JsonObject, runs: Json[], now = Date.now()): string {
  const ownRuns = runs.map(object).filter(run => run.routineId === routine.id);
  const active = ownRuns.find(run => ["pending", "starting", "running", "recovering"].includes(string(run.status)));
  if (active) return runLabel(active, now);
  if (routine.lastError) return "排程需要处理";
  const last = ownRuns[0];
  if (last && ["failed", "interrupted"].includes(string(last.status))) return `上次运行${runLabel(last, now)}`;
  return array(routine.triggerDescriptions).map(value => string(value)).join(" · ");
}

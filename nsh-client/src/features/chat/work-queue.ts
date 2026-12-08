import { signal } from "nsh";
import type { AppStore } from "../../app/store";
import { mutationScope, readContext, sameValue, type WorkQueueMethod } from "../../app/protocol";
import { array, object, string, type JsonObject } from "../contracts";

export type WorkQueueContext = { config: JsonObject; task: JsonObject; work: JsonObject[] };
export type WorkQueueTicket = { botId: string; taskId: string; sessionId: string; generation: string; context: JsonObject };
type QueueStore = Pick<AppStore, "tick" | "snapshot" | "state" | "online" | "botId" | "selectionAction" | "threadOpenState" | "mutationReceipts" | "mutateWorkQueue" | "notify">;

const live = (task: JsonObject) => task.status === "working" || task.status === "needsYou";
const knownStatuses = new Set(["waiting", "working", "needsYou", "done", "failed", "stopped"]);

export function workQueueContext(snapshot: JsonObject, botId: string, taskId: string): WorkQueueContext | null {
  const truncated = object(snapshot.truncated);
  if (!botId || !taskId || truncated.bots === true || truncated.budget === true || !Array.isArray(snapshot.bots)) return null;
  const owners = array(snapshot.bots).map(object).filter(owner => owner.id === botId);
  if (owners.length !== 1 || owners[0].truncated === true) return null;
  const config = object(owners[0].config);
  if (!Array.isArray(config.work)) return null;
  const work = array(config.work).map(object);
  if (work.some(task => !string(task.id) || !knownStatuses.has(string(task.status))) || new Set(work.map(task => task.id)).size !== work.length) return null;
  const task = work.find(row => row.id === taskId);
  return task ? { config, task, work } : null;
}

export function workQueueGivers(context: WorkQueueContext): JsonObject[] {
  return context.work.filter(task => live(task) && task.source == null && task.seat === true && task.origin === "bot");
}

export function workQueueEligible(method: WorkQueueMethod, context: WorkQueueContext | null, insteadOf?: string): boolean {
  if (!context) return false;
  const { config, task, work } = context;
  if (method === "stopWork") return live(task) || task.status === "waiting";
  if (method === "retryWork") return (task.status === "failed" || task.status === "stopped") && object(task.source).kind !== "request";
  if (task.status !== "waiting") return false;
  if (method === "workStartAnyway") return typeof config.slowNearLimit === "boolean" && object(task.wait).kind === "usage";
  if (work.length >= 200) return false;
  const first = work.find(row => row.status === "waiting");
  if (method === "workFirst") return first?.id !== task.id;
  if (first?.id !== task.id || !Object.prototype.hasOwnProperty.call(task, "wait")
    || task.wait !== null && !["next", "behind"].includes(string(object(task.wait).kind))) return false;
  const limit = config.maxThreads === null ? null : typeof config.maxThreads === "number" && Number.isFinite(config.maxThreads)
    ? Math.min(6, Math.max(1, Math.round(config.maxThreads))) : 3;
  if (limit === null || work.filter(row => typeof row.seat === "boolean" ? row.seat : live(row)).length < limit) return false;
  const givers = workQueueGivers(context);
  return insteadOf === undefined ? givers.length > 0 : givers.some(giver => giver.id === insteadOf);
}

export function createWorkQueue(store: QueueStore) {
  const pending = signal(false);
  const notice = signal("");
  let alive = true;
  const available = (botId: string) => alive && !pending() && store.online() && store.botId() === botId
    && !store.selectionAction() && !store.threadOpenState()?.pending
    && !store.mutationReceipts().some(receipt => receipt.scope === mutationScope("stopWork", { botId }) && receipt.outcome === "unknown");
  const context = (botId: string, taskId: string) => workQueueContext(store.snapshot(), botId, taskId);
  const can = (method: WorkQueueMethod, botId: string, taskId: string, insteadOf?: string) => available(botId) && workQueueEligible(method, context(botId, taskId), insteadOf);
  const current = (ticket: WorkQueueTicket) => alive && store.state().sessionId === ticket.sessionId && store.state().generation === ticket.generation
    && sameValue(readContext(store.snapshot(), true), ticket.context);
  const capture = (method: WorkQueueMethod, botId: string, taskId: string): WorkQueueTicket | null => {
    store.tick();
    if (!can(method, botId, taskId)) return null;
    return { botId, taskId, sessionId: string(store.state().sessionId), generation: string(store.state().generation), context: readContext(store.snapshot(), true) };
  };
  const run = async (method: WorkQueueMethod, ticket: WorkQueueTicket, label: string, insteadOf?: string) => {
    store.tick();
    if (!current(ticket) || !can(method, ticket.botId, ticket.taskId, insteadOf)) {
      if (alive) { notice.set("原任务、选择代次或队列资格已变化；本次未提交。"); store.notify(notice()); }
      return;
    }
    pending.set(true); notice.set("");
    try {
      const body: JsonObject = { botId: ticket.botId, taskId: ticket.taskId };
      if (method === "workCutIn" && insteadOf !== undefined) body.insteadOf = insteadOf;
      const receipt = await store.mutateWorkQueue(method, body, label, ticket);
      if (current(ticket)) { notice.set(receipt.message); store.notify(receipt.message); }
    } finally { pending.set(false); }
  };
  return { can, capture, current, run, context, pending: () => pending(), notice: () => notice(), close: () => { alive = false; } };
}

import type { JsonObject } from "../features/contracts";

export const workQueueMethods = ["stopWork", "workFirst", "workStartAnyway", "workCutIn", "retryWork"] as const;
export type WorkQueueMethod = typeof workQueueMethods[number];
export const isWorkQueueMethod = (method: string): method is WorkQueueMethod => workQueueMethods.some(value => value === method);

const botMethods = new Set(["memory", "memoryFile", "library", "readFile", "readArtifact", "readUpload", "threadHistory", "mainHistory", "routines", "updateBot", "deleteBot", "stop", "stopWork", "workFirst", "workStartAnyway", "workCutIn", "retryWork", "renameWork", "dropWork", "startWork", "saveRoutine", "setRoutineEnabled", "deleteRoutine", "runRoutine", "cancelFollowUp", "respondPermission", "respondDecision", "steer", "unqueue", "renameArtifact", "setThreadModel"]);

export function botScoped(method: string, body: JsonObject): boolean {
  return botMethods.has(method) || method === "olderThreads" && body.botId !== undefined;
}

export function readContext(snapshot: JsonObject, scoped: boolean): JsonObject {
  return scoped ? { online: snapshot.online === true, historyGeneration: snapshot.historyGeneration ?? null, selectedBot: snapshot.selectedBot ?? null, selectedThread: snapshot.selectedThread ?? null } : { online: snapshot.online === true };
}

export function sameValue(left: unknown, right: unknown, depth = 0): boolean {
  if (left === right) return true;
  if (depth >= 64 || left === null || right === null || typeof left !== "object" || typeof right !== "object" || Array.isArray(left) !== Array.isArray(right)) return false;
  const leftKeys = Object.keys(left).sort();
  const rightKeys = Object.keys(right).sort();
  return leftKeys.length === rightKeys.length && leftKeys.every((key, index) => key === rightKeys[index]
    && sameValue((left as Record<string, unknown>)[key], (right as Record<string, unknown>)[key], depth + 1));
}

export function mutationScope(method: string, body: JsonObject): string {
  let family = "extensions";
  if (method === "createBot") family = "roster";
  else if (botScoped(method, body)) family = "bot";
  else if (method === "createWorkflow") family = "workflowList";
  else if (["renameWorkflow", "deleteWorkflow", "setWorkflowEnabled", "saveWorkflowGraph", "saveWorkflowScript", "restoreWorkflowVersion", "startWorkflowRun", "runWorkflowStep", "stopWorkflowRun", "retryWorkflowStep", "decideWorkflowStep"].includes(method)) family = "workflows";
  else if (["setUsageShown", "setUsageOrder"].includes(method)) family = "usage";
  else if (["networkCreate", "networkJoin", "networkInvite", "networkLeave"].includes(method)) family = "network";
  else if (method === "agentAuth") family = "agentAuth";
  const target = family === "bot" ? body.botId ?? body.id ?? null : family === "agentAuth" ? [body.backend ?? null, body.loginProfile ?? null] : null;
  return JSON.stringify([family, target]);
}

export function mutationTarget(body: JsonObject, method = ""): JsonObject {
  const target = Object.fromEntries(["botId", "id", "taskId", "insteadOf", "entryId", "seq", "expectedRev", "artifactId", "versionId", "requestId", "nodeId", "runId", "stepId", "baseRevision", "backend", "loginProfile", "network"]
    .filter(key => body[key] !== undefined).map(key => [key, body[key]]));
  if (method === "setThreadModel") target.model = body.model;
  return JSON.parse(JSON.stringify(target)) as JsonObject;
}

export function acceptedThreadModel(value: unknown, evidence: unknown): boolean {
  return sameValue(value, { agentChanged: false, loginChanged: false })
    && evidence !== null && typeof evidence === "object" && !Array.isArray(evidence)
    && (evidence as Record<string, unknown>).kind === "accepted";
}

import { expect, test } from "nsh/test";
import { trayWorkTargets } from "../../src/app/tray-work";
import type { JsonObject } from "../../src/features/contracts";

const snapshot = (): JsonObject => ({ bots: [
  { id: "bot-a", config: { work: [
    { id: "running", title: "Running task", status: "working" },
    { id: "waiting", title: "Waiting task", status: "waiting" },
    { id: "done", title: "Done task", status: "done" },
  ] } },
  { id: "bot-b", config: { work: [{ id: "needs-you", title: "Needs you", status: "needsYou" }] } },
] });

test("tray shows only stoppable queued work with exact Bot/task identity", () => {
  expect(trayWorkTargets(snapshot())).toEqual([
    { botId: "bot-a", taskId: "running", title: "Running task" },
    { botId: "bot-b", taskId: "needs-you", title: "Needs you" },
  ]);
});

test("incomplete and ambiguous owners or task IDs fail closed", () => {
  const partial = snapshot(); partial.truncated = { bots: true };
  expect(trayWorkTargets(partial)).toEqual([]);
  const duplicateBot = snapshot(); (duplicateBot.bots as JsonObject[]).push((duplicateBot.bots as JsonObject[])[0]);
  expect(trayWorkTargets(duplicateBot)).toEqual([]);
  const duplicateTask = snapshot();
  const work = (((duplicateTask.bots as JsonObject[])[0].config as JsonObject).work as JsonObject[]);
  work.push({ ...work[0] });
  expect(trayWorkTargets(duplicateTask)).toEqual([{ botId: "bot-b", taskId: "needs-you", title: "Needs you" }]);
  const incompleteOwner = snapshot(); (incompleteOwner.bots as JsonObject[])[0].truncated = true;
  expect(trayWorkTargets(incompleteOwner)).toEqual([{ botId: "bot-b", taskId: "needs-you", title: "Needs you" }]);
  const truncatedWork = snapshot(); (((truncatedWork.bots as JsonObject[])[0].config as JsonObject).workTruncated = true);
  expect(trayWorkTargets(truncatedWork)).toEqual([{ botId: "bot-b", taskId: "needs-you", title: "Needs you" }]);
});

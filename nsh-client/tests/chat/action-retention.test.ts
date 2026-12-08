import { expect, test } from "nsh/test";
import { entryKey, entryTarget, MAX_ACTIONS } from "../../src/features/chat/session";
import { harness, permission, targetA } from "./harness";

test("ordinary missing or terminal projection fields cannot settle an accepted card request", async () => {
  const { session, port, state } = harness();
  const card = permission();
  state.messages = [card];
  const entry = entryTarget(card);
  await session.entryAction(port, targetA, { kind: "permission", entry, optionId: "allow-id" }, true);
  session.reconcile([{ ...card, rev: 2, data: { ...card.data, status: "answered" } }]);
  expect(session.actionState(entryKey(entry))?.accepted).toBe(true);
  expect(session.entryBusy(targetA, entry)).toBe(true);
  session.reconcile([{ ...card, rev: 3, data: {} }]);
  expect(session.actionState(entryKey(entry))?.accepted).toBe(true);
  expect(state.actions.length).toBe(1);
});

test("128 unproven accepted requests stay retained and visibly block new related submissions", async () => {
  const { session, port, state } = harness();
  for (let index = 0; index < MAX_ACTIONS; index++) {
    const card = { ...permission(), id: `card-${index}`, seq: index };
    state.messages = [card];
    await session.entryAction(port, targetA, { kind: "permission", entry: entryTarget(card), optionId: "allow-id" }, true);
  }
  const next = { ...permission(), id: "next-card", seq: 1000 };
  state.messages = [next];
  expect(session.actionCapacityReached()).toBe(true);
  expect(session.entryBusy(targetA, entryTarget(next))).toBe(true);
  expect(session.actionBlocked('stop:["bot-a",null,null]')).toBe(true);
  expect(await session.entryAction(port, targetA, { kind: "permission", entry: entryTarget(next), optionId: "allow-id" }, true)).toBe(false);
  expect(session.actionState(entryKey({ botId: "bot-a", id: "card-0", seq: 0 }))?.accepted).toBe(true);
  expect(state.actions.length).toBe(MAX_ACTIONS);
});

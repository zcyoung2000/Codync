import { expect, test } from "nsh/test";
import { object } from "../../src/features/contracts";
import { createStopFixture, flush } from "./fixture";

test("an exact late stop receipt unlocks only after explicit review and is acknowledged after Session consumes it", async () => {
  const { native, store, conversation, session, unknownStop } = createStopFixture();
  try {
    const target = conversation.target()!;
    session.edit(target, { text: "Next message remains editable" });
    await unknownStop();
    expect(session.stopState(target)?.unknown).toBe(true);
    expect(session.actionBlocked('stop:["bot-original",null,null]')).toBe(true);
    native.publish("Succeeded"); store.tick(); await flush();
    expect(session.stopState(target)?.unknown).toBe(true);
    expect(native.calls.filter(call => call.name === "ackApi").length).toBe(0);
    expect(await session.reviewStop(conversation, target, true)).toBe(true);
    await flush();
    expect(session.stopState(target)?.unknown).toBe(false);
    expect(session.stopState(target)?.notice).toContain("已受理原停止请求");
    expect(session.stopState(target)?.notice).toContain("后续状态为准");
    expect(session.draft(target).text).toBe("Next message remains editable");
    expect(native.calls.filter(call => call.name === "stop").length).toBe(1);
    expect(native.calls.filter(call => call.name === "ackApi").map(call => call.body)).toEqual([{ id: native.lastRuntimeId }]);
  } finally { store.close(); }
});

test("Unknown or foreign-target stop results stay locked and unacknowledged", async () => {
  const { native, store, conversation, session, unknownStop } = createStopFixture();
  try {
    const target = conversation.target()!;
    await unknownStop();
    for (const changes of [{ outcome: "Unknown" }, { botId: "bot-other" }, { label: "startThread" }].map(value => object(value))) {
      native.publish("Succeeded", changes); store.tick();
      await session.reviewStop(conversation, target, true);
      expect(session.stopState(target)?.unknown).toBe(true);
      expect(session.stopState(target)?.receipt?.id).toBe(native.lastRuntimeId);
      expect(native.calls.filter(call => call.name === "ackApi").length).toBe(0);
    }
    expect(native.calls.filter(call => call.name === "stop").length).toBe(1);
  } finally { store.close(); }
});

test("a returned target reviews the original epoch while another Bot cannot review that stop", async () => {
  const { native, store, conversation, session, unknownStop } = createStopFixture();
  try {
    const original = conversation.target()!;
    await unknownStop();
    native.botId = "bot-other"; native.generation = "2"; store.tick();
    expect(session.canReviewStop(conversation, conversation.target()!, true)).toBe(false);
    native.botId = "bot-original"; native.generation = "3"; store.tick();
    const current = conversation.target()!;
    session.edit(current, { text: "New input after returning" });
    native.publish("Succeeded"); store.tick();
    await session.reviewStop(conversation, current, true); await flush();
    expect(session.stopState(current)?.receipt?.target).toEqual(original);
    expect(session.draft(current).text).toBe("New input after returning");
    expect(native.calls.filter(call => call.name === "stop").map(call => call.body)).toEqual([{ botId: "bot-original", generation: "1" }]);
    expect(native.calls.filter(call => call.name === "ackApi").length).toBe(1);
  } finally { store.close(); }
});

test("a reviewed request cannot replace its original id or target epoch with another terminal result", async () => {
  const { store, conversation, session, unknownStop } = createStopFixture();
  try {
    const target = conversation.target()!;
    await unknownStop();
    const original = session.stopState(target)!.receipt!;
    for (const changed of [{ id: "another-stop" }, { target: { ...target, epoch: target.epoch + 1 } }]) {
      conversation.reviewStop = async () => ({ ...original, ...changed, outcome: "succeeded" });
      await session.reviewStop(conversation, target, true);
      expect(session.stopState(target)?.unknown).toBe(true);
      expect(session.stopState(target)?.receipt).toEqual(original);
    }
  } finally { store.close(); }
});

test("a failed original stop unlocks for a new explicit stop intent without resubmitting during review", async () => {
  for (const outcome of ["Rejected", "NotSent"]) {
    const { native, store, conversation, session, unknownStop } = createStopFixture();
    try {
      const target = conversation.target()!;
      await unknownStop();
      native.publish(outcome); store.tick();
      await session.reviewStop(conversation, target, true); await flush();
      expect(session.stopState(target)?.unknown).toBe(false);
      expect(native.calls.filter(call => call.name === "stop").length).toBe(1);
      await unknownStop();
      expect(native.calls.filter(call => call.name === "stop").length).toBe(2);
      expect(session.stopState(target)?.unknown).toBe(true);
    } finally { store.close(); }
  }
});

test("without a runtime stop id, explicit review remains Unknown and does not consume the retained command", async () => {
  const { native, store, conversation, session } = createStopFixture();
  try {
    native.missingRuntimeId = true;
    const target = conversation.target()!;
    await session.stop(conversation, target, true);
    expect(session.stopState(target)?.receipt?.id).toBe("command:1");
    expect(session.stopState(target)?.unknown).toBe(true);
    await session.reviewStop(conversation, target, true);
    expect(session.stopState(target)?.unknown).toBe(true);
    expect(native.calls.map(call => call.name)).toEqual(["stop"]);
    expect(Object.keys(native.commands)).toEqual(["1"]);
  } finally { store.close(); }
});

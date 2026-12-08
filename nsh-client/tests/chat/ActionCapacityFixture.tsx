import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { ChatPage } from "../../src/features/chat/ChatPage";
import { entryTarget, MAX_ACTIONS } from "../../src/features/chat/session";
import type { FeatureClient } from "../../src/features/contracts";
import { Button } from "../../src/ui/Button";
import { harness, permission, targetA } from "./harness";

function ActionCapacityFixture() {
  const { session, port, state } = harness();
  const ready = signal(false);
  const client: FeatureClient = { online: () => true, botId: () => targetA.botId, botConfig: () => ({}),
    read: async () => { throw new Error("fixture has no Host"); }, mutate: async () => { throw new Error("fixture has no Host"); }, notify: () => {} };
  const prepare = async () => {
    for (let index = 0; index < MAX_ACTIONS; index++) {
      const card = { ...permission(), id: `retained-${index}`, seq: index };
      state.messages = [card];
      await session.entryAction(port, targetA, { kind: "permission", entry: entryTarget(card), optionId: "allow-id" }, true);
    }
    state.messages = [{ ...permission(), id: "new-permission", seq: 1000 }, { id: "new-queued", botId: "bot-a", seq: 1001, rev: 9, kind: "user", text: "后续消息仍在排队，不能越过待确认操作。", data: { status: "queued" } }];
    state.activity.working = true; state.activity.canStop = true;
    ready.set(true);
  };
  return <View class="flex-1 bg-background">
    <If when={!ready()}><Text>隔离容量场景 · 无网络</Text><Button label="加载容量状态" onPress={() => void prepare()} /></If>
    <If when={ready()}><ChatPage client={client} conversation={port} /></If>
  </View>;
}

mount(() => <Window id="main"><ActionCapacityFixture /></Window>);

import { mount, signal, Text, View } from "nsh";
import { ChatPage } from "../../src/features/chat/ChatPage";
import { Button } from "../../src/ui/Button";
import type { FeatureClient } from "../../src/features/contracts";
import type { SendReceipt } from "../../src/features/chat/contracts";
import { deferred, harness, sendReceipt, targetA } from "../chat/harness";

function RecoveryFixture() {
  const { session, port, state } = harness();
  const pending = deferred<SendReceipt>();
  const calls = signal(0);
  state.messages = [];
  port.send = async () => { calls.update(value => value + 1); return pending.promise; };
  session.edit(targetA, { text: "Original message before failure" });
  const client: FeatureClient = {
    online: () => true, botId: () => targetA.botId, botConfig: () => ({}), notify: () => {},
    read: async () => { throw new Error("Host reads prohibited"); },
    mutate: async () => { throw new Error("Host mutations prohibited"); },
  };
  return <View class="min-h-0 flex-1">
    <Button label="Reject original send" testID="fixture-reject-send" onPress={() => pending.resolve(sendReceipt(targetA, "rejected"))} />
    <ChatPage client={client} conversation={port} />
    <Text testID="fixture-send-count">{`send-count:${calls()}`}</Text>
  </View>;
}

mount(RecoveryFixture);

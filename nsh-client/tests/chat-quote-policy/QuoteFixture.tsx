import { mount, signal, Text, View } from "nsh";
import { ChatPage } from "../../src/features/chat/ChatPage";
import { laneKey } from "../../src/features/chat/session";
import type { FeatureClient } from "../../src/features/contracts";
import { harness, message, sendReceipt, threadOne } from "../chat/harness";

function QuoteFixture() {
  const { session, port, state } = harness();
  const dispatch = signal("");
  state.target = threadOne;
  state.messages = [message("thread-source", threadOne.threadId)];
  state.activity.talk = true;
  state.activity.talkFiles = false;
  session.restoreDrafts({ version: 1, lanes: [{ key: laneKey(threadOne), text: "Saved thread response", files: [],
    reply: { id: "legacy-source", author: "user", text: "Old quote" } }] });
  port.send = async (target, text, files, reply) => {
    dispatch.set(JSON.stringify({ operation: "send", target, text, files, reply }));
    return sendReceipt(target);
  };
  const client: FeatureClient = {
    online: () => true,
    botId: () => threadOne.botId,
    botConfig: () => ({}),
    read: async () => { throw new Error("No Host read allowed in quote fixture"); },
    mutate: async () => { throw new Error("No Host mutation allowed in quote fixture"); },
    notify: () => {},
  };
  return <View class="min-h-0 flex-1">
    <ChatPage client={client} conversation={port} />
    <Text testID="quote-fixture-dispatch">{dispatch()}</Text>
  </View>;
}

mount(QuoteFixture);

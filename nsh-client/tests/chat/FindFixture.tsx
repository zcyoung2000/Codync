import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { ChatPage } from "../../src/features/chat/ChatPage";
import type { ChatEntry, ChatTarget } from "../../src/features/chat/contracts";
import type { FeatureClient } from "../../src/features/contracts";
import { Button } from "../../src/ui/Button";
import { harness, message, targetA, targetB } from "./harness";

function FindFixture() {
  const target = signal<ChatTarget>({ ...targetA });
  const entries = signal<ChatEntry[]>([
    { ...message("first"), seq: 1, text: "A **shared** result and shared `code`." },
    { ...message("second"), seq: 2, kind: "user", text: "SHARED next" },
  ]);
  const { port } = harness();
  const conversation = { ...port, target: () => target(), messages: () => entries(), threads: () => [] };
  const client: FeatureClient = { online: () => true, botId: () => target().botId, botConfig: () => ({}), notify: () => {},
    async read() { throw new Error("No Host in find fixture"); }, async mutate() { throw new Error("No Host in find fixture"); } };
  return <View class="flex-1 min-h-0 bg-background">
    <Text class="px-4 pt-3 text-xs text-muted-foreground">会话查找 fixture · 无网络与系统操作</Text>
    <View class="flex-row gap-2 p-3"><Button label="插入更早消息" onPress={() => entries.update(current => [{ ...message("older"), seq: 0, text: "shared older" }, ...current])} /><Button label="切换会话" onPress={() => { target.set({ ...targetB }); entries.set([{ ...message("other", "bot-b"), text: "Another conversation" }]); }} /></View>
    <ChatPage client={client} conversation={conversation} />
  </View>;
}

mount(() => <Window id="main" title="Codync · conversation find"><FindFixture /></Window>);

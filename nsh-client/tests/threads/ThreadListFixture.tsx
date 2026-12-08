import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { MainWindow } from "../../src/app/MainWindow";
import { createStore } from "../../src/app/store";
import { createPreferences } from "../../src/app/preferences";
import { object, type JsonObject } from "../../src/features/contracts";
import { Button } from "../../src/ui/Button";
import { FixtureSession } from "../shell/FixtureSession";

class ThreadsFixtureSession extends FixtureSession {
  opened = signal<JsonObject[]>([]);
  long = false;
  override poll(): JsonObject {
    const base = super.poll();
    const first: JsonObject[] = [
      { id: "needs", thread: "thread-needs", title: "核对授权边界", status: "needsYou", createdAt: 30 },
      { id: "live", thread: "thread-live", title: "实现消息流", status: "working", createdAt: 20 },
      { id: "waiting", thread: null, title: "等待空闲 Agent", status: "waiting", createdAt: 40 },
      { id: "done", thread: "thread-done", title: "修复标题换行", status: "done", createdAt: 50 },
    ];
    if (this.long) first.push(...Array.from({ length: 200 }, (_, index): JsonObject => ({ id: `long-${index}`, thread: `thread-long-${index}`, title: `需要自然截断与换行的长工作标题 · ${index}`, status: "done", createdAt: 100 + index })));
    return { ...base, snapshot: { ...object(base.snapshot), bots: [
      { id: "fixture-bot-a", name: "Research", backend: "fixture", config: { kind: "agent", work: first } },
      { id: "fixture-bot-b", name: "Writing", backend: "fixture", config: { kind: "agent", work: [
        { id: "draft", thread: "thread-draft", title: "撰写文档", status: "working", createdAt: 60 },
        { id: "failed", thread: "thread-failed", title: "失败任务", status: "failed", createdAt: 10 },
      ] } },
    ] } };
  }
  override command(name: string, payload: JsonObject): JsonObject {
    if (name === "loadThread") this.opened.update(rows => [...rows, { ...payload }]);
    return super.command(name, payload);
  }
  override async read(method: string, body: JsonObject): Promise<JsonObject> {
    const envelope = await super.read(method, body);
    return method === "olderThreads" ? { ...envelope, value: { threads: [{ botId: "fixture-bot-b", id: "old", thread: "thread-old", title: "历史评审", status: "stopped", createdAt: 1, endedAt: 5 }], more: false } } : envelope;
  }
}

function ThreadListFixture() {
  const native = new ThreadsFixtureSession();
  const store = createStore(native);
  const preferences = createPreferences();
  store.page.set("threads");
  cleanup(() => { store.close(); preferences.close(); });
  return <View class="flex-1"><MainWindow store={store} preferences={preferences} chat={() => <View class="flex-1 justify-center gap-4 p-8">
    <Text role="header" class="text-lg text-foreground">独立线程列表验收</Text><Text class="text-sm text-muted-foreground">真实 TSX Shell 与 store，脚本 Session，无 Host 或账户连接。</Text>
    <Button label="载入 200 项长列表" onPress={() => { native.long = true; store.tick(); }} />
    <Text testID="thread-opened" class="text-sm text-foreground">{JSON.stringify(native.opened())}</Text>
  </View>} /></View>;
}

mount(() => <Window id="main" title="Codync · threads fixture" defaultSize={{ width: 1200, height: 900 }} titleBar={{ style: "hidden", height: 56, controlsOffset: { x: 12, y: 22 } }}><ThreadListFixture /></Window>);

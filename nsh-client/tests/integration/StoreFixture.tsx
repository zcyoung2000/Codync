import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createStore, type NativeSession } from "../../src/app/store";
import { botScoped, mutationScope, readContext } from "../../src/app/protocol";
import { object, string, type JsonObject } from "../../src/features/contracts";
import { Button } from "../../src/ui/Button";

class ScriptedSession implements NativeSession {
  readonly generation = "1";
  selected: string | null = null;
  busy = false;
  pollError = false;
  forged = false;
  results: JsonObject = {};
  reads: JsonObject[] = [];
  actions = 0;
  acks: string[] = [];
  private sequence = 0;
  poll(): JsonObject {
    if (this.busy) return { contract: 1, sessionId: "store-fixture", busy: true };
    if (this.pollError) return { contract: 1, sessionId: "store-fixture", error: { message: "fixture poll failed" } };
    return { contract: 1, sessionId: "store-fixture", generation: "1", connected: true, selecting: false, closed: false, commands: this.results,
      snapshot: { online: true, selectedBot: this.selected, selectedThread: null, historyGeneration: "1", bots: [], messages: [] } };
  }
  command(name: string, payload: JsonObject): JsonObject {
    if (name === "connect" || name === "refresh") this.pollError = false;
    if (name === "ackCommand") { this.acks.push(string(payload.id)); delete this.results[string(payload.id)]; return { ok: true }; }
    const id = String(++this.sequence);
    if (name === "api") {
      this.actions++;
      const body = object(payload.body);
      this.results[id] = { pending: false, ok: true, kind: "featureAction", command: "api", method: payload.method ?? null, scope: mutationScope(string(payload.method), body), generation: "1",
        context: readContext(object(this.poll().snapshot), botScoped(string(payload.method), body)), outcome: "unknown", message: "隔离 fixture：传输结果未知" };
    } else {
      this.results[id] = { pending: false, ok: true, command: name, generation: this.generation, context: null, outcome: "succeeded" };
    }
    return { ok: true, requestId: id };
  }
  async read(method: string, body: JsonObject): Promise<JsonObject> {
    this.reads.push(body);
    return { ok: true, requestId: "1", sessionId: "store-fixture", generation: "1", method, botId: body.botId ?? null, context: readContext(object(this.poll().snapshot), body.botId !== undefined),
      request: this.forged ? { ...body, id: "wrong-target" } : body, value: { backends: [] } };
  }
  close(): void {}
}

function StoreFixture() {
  const native = new ScriptedSession();
  const store = createStore(native);
  const result = signal("");
  const run = (operation: () => Promise<string>) => { result.set("running"); void operation().then(result.set).catch(error => result.set(`error:${String(error)}`)); };
  cleanup(store.close);
  return <View class="flex-1 gap-3 bg-background p-5">
    <Text>隔离 Store fixture · 无网络</Text>
    <Button label="Global read" onPress={() => run(async () => { await store.feature.read("hello", {}); return `global:${JSON.stringify(native.reads[0])}`; })} />
    <Button label="Forged envelope" onPress={() => run(async () => { native.forged = true; try { await store.feature.read("hello", {}); return "incorrectly-accepted"; } catch { return "forged-rejected"; } })} />
    <Button label="Unknown mutation" onPress={() => run(async () => {
      const first = await store.feature.mutate("setUsageShown", { id: "provider", shown: false }, "隔离动作");
      const second = await store.feature.mutate("setUsageOrder", { ids: ["provider"] }, "重复目标");
      return JSON.stringify({ first: first.outcome, second: second.outcome, sameId: first.id === second.id, actions: native.actions, acks: native.acks, retained: store.mutationReceipts().length });
    })} />
    <Button label="Busy poll timeout" onPress={() => run(async () => { native.busy = true; try { await store.wait(() => null, 50); return "incorrectly-resolved"; } catch { return "independent-timeout"; } finally { native.busy = false; } })} />
    <Button label="Recover connection" onPress={() => run(async () => { native.pollError = true; store.tick(); await store.connect(); return store.fault() ? "recovery-failed" : "recovered"; })} />
    <Text testID="store-result">{result()}</Text>
  </View>;
}

mount(() => <Window id="main"><StoreFixture /></Window>);

import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { createArchive } from "../../src/app/archive";
import type { FeatureClient, Json, JsonObject } from "../../src/features/contracts";
import { Button } from "../../src/ui/Button";

function ArchiveFixture() {
  const state = signal<JsonObject>({ sessionId: "archive-fixture", revision: 1 });
  const generation = signal("1");
  const online = signal(true);
  const enabled = signal(true);
  const calls = signal<JsonObject[]>([]);
  let hold = false;
  let fail = false;
  let pending: (() => void) | undefined;
  const feature: FeatureClient = {
    online, botId: () => null, botConfig: () => ({}), notify: () => {},
    async read(method, body) {
      if (method !== "olderThreads") throw new Error("Unexpected fixture read");
      const oldGeneration = generation();
      const before = body.before;
      calls.update(current => [...current, body]);
      if (fail) throw new Error("fixture archive offline");
      const value: Json = { threads: [{ botId: "bot-a", id: `${oldGeneration}-${before ?? "first"}`, thread: `thread-${oldGeneration}-${before ?? "first"}`, title: "Archive work", endedAt: before === undefined ? 100 : 50 }], more: before === undefined };
      if (hold) { hold = false; return new Promise(resolve => { pending = () => resolve(value); }); }
      return value;
    },
    async mutate() { throw new Error("Archive fixture does not mutate"); },
  };
  const archive = createArchive({ state, generation, online, feature }, enabled);
  return <View class="flex-1 gap-3 bg-background p-5">
    <Text>Isolated archive fixture</Text>
    <Button label="Load older" onPress={() => void archive.load()} />
    <Button label="Unrelated poll" onPress={() => state.update(current => ({ ...current, revision: Number(current.revision) + 1 }))} />
    <Button label="Hold next read" onPress={() => { hold = true; void archive.load(); }} />
    <Button label="Change generation" onPress={() => generation.update(current => String(Number(current) + 1))} />
    <Button label="Release held read" onPress={() => { pending?.(); pending = undefined; }} />
    <Button label="Disconnect" onPress={() => online.set(false)} />
    <Button label="Fail refresh" onPress={() => { fail = true; archive.refresh(); }} />
    <Button label="Retry refresh" onPress={() => { fail = false; archive.refresh(); }} />
    <Button label="Hide archive" onPress={() => enabled.set(false)} />
    <Text testID="archive-state">{JSON.stringify({ rows: archive.rows().map(row => row.id), calls: calls(), loading: archive.loading(), more: archive.more(), error: archive.error() })}</Text>
  </View>;
}

mount(() => <Window id="main"><ArchiveFixture /></Window>);

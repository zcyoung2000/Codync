import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import type { FeatureClient, JsonObject, MutationResult } from "../../src/features/contracts";
import { MemoryPage } from "../../src/features/memory/MemoryPage";
import { Button } from "../../src/ui/Button";
import { file, memory } from "./fixtures";

function MemoryFixture() {
  const bot = signal("alpha");
  const online = signal(true);
  const empty = signal(false);
  const failedRead = signal(false);
  const outcome = signal<MutationResult["outcome"]>("succeeded");
  const config = signal<JsonObject>({ backend: "claude", cwd: "/fixture", sharedMemory: true,
    harnessMemory: false, harnessMemoryShared: false, memoryRev: 5 });
  let receipt = 0;
  const client: FeatureClient = {
    online, botId: bot, botConfig: () => ({ ...config(), id: bot() }),
    async read(method, body) {
      if (failedRead()) throw new Error("Fixture read rejected");
      if (method === "memoryFile") return file(String(body.botId), body.shared === true);
      if (method !== "memory") throw new Error("Unexpected fixture method");
      const result = memory(String(body.botId), Number(config().memoryRev));
      result.shared = config().sharedMemory;
      if (empty()) {
        result.yours = { entries: [], used: 0, cap: 400 };
        result.bot = { entries: [], used: 0, cap: 800 };
        result.files = { yours: { files: [], folder: "/fixture/shared" }, bot: { files: [], folder: "/fixture/bot" }, cap: 2000, folderCap: 20 };
        result.dreams = [];
        result.projectMemory = null;
      }
      return result;
    },
    async mutate(method, body) {
      if (method !== "updateBot") throw new Error("Unexpected fixture mutation");
      const result = outcome();
      if (result === "succeeded" && body.id === bot()) {
        config.update(value => ({ ...value, ...(typeof body.sharedMemory === "boolean" ? { sharedMemory: body.sharedMemory } : {}),
          ...(typeof body.harnessMemory === "boolean" ? { harnessMemory: body.harnessMemory } : {}), memoryRev: Number(value.memoryRev) + 1 }));
      }
      return { id: String(++receipt), outcome: result, message: "fixture" };
    },
    notify() {},
  };
  const bump = () => config.update(value => ({ ...value, memoryRev: Number(value.memoryRev) + 1 }));
  return <View class="flex-1 bg-background">
    <View class="flex-row flex-wrap gap-2 p-2">
      <Text class="text-xs text-muted-foreground">Memory 本地 fixture</Text>
      <Button label="Fixture: beta" onPress={() => bot.set("beta")} />
      <Button label="Fixture: alpha" onPress={() => bot.set("alpha")} />
      <Button label="Fixture: offline" onPress={() => online.set(!online())} />
      <Button label="Fixture: shared harness" onPress={() => config.update(value => ({ ...value, backend: "gemini", harnessMemory: null, harnessMemoryShared: true }))} />
      <Button label="Fixture: Unknown" onPress={() => outcome.set("unknown")} />
      <Button label="Fixture: empty" onPress={() => { empty.set(!empty()); bump(); }} />
      <Button label="Fixture: error" onPress={() => { failedRead.set(!failedRead()); bump(); }} />
    </View>
    <MemoryPage client={client} />
  </View>;
}

mount(() => <Window id="memory-fixture" title="Memory fixture"><MemoryFixture /></Window>);

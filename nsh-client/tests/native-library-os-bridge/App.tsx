import { cleanup, mount, signal, Text, View, ScrollView } from "nsh";
import { Window } from "nsh/desktop";
import { Button } from "nsh/base";
import { harness, type Operation } from "./controller";

function Fixture() {
  const status = signal("IDLE; connect only to the fixture launcher");
  const transcript = signal<string[]>([]);
  const report = (value: string) => { status.set(value); transcript.set([...transcript(), value].slice(-12)); };
  const fixture = harness(report);
  const action = (work: () => Promise<unknown>) => { void work().catch(error => report("ERROR " + String(error))); };
  const run = (method: Operation, empty = false) => action(() => fixture.run(method, empty));
  cleanup(() => fixture.dispose());
  const control = (id: string, label: string, pressed: () => void) => <Button testID={id} onPress={pressed}
    class="bg-secondary rounded-md px-3 py-2"><Text class="text-foreground">{label}</Text></Button>;
  return <View class="flex-1 bg-background p-5 gap-3">
    <Text class="text-lg font-semibold text-foreground">Library OS bridge fixture</Text>
    <Text class="text-sm text-foreground">System actions require a disposable macOS VM, disconnected network and no production credentials. No Remote session is created.</Text>
    <View class="flex-row flex-wrap gap-2">
      {control("connect", "Connect fixture", () => action(() => fixture.connect()))}
      {control("read", "Verify reads (no OS action)", () => action(() => fixture.verifyReads()))}
      {control("artifact-save", "Save artifact", () => run("saveArtifact"))}
      {control("file-save", "Save Bot file", () => run("saveBotFile"))}
      {control("empty-save", "Save empty file", () => run("saveBotFile", true))}
      {control("artifact-open", "Open artifact in default app", () => run("openArtifactInBrowser"))}
      {control("cancel", "Cancel active request", () => { fixture.cancel(); })}
      {control("switch", "Cancel and switch Bot", () => action(() => fixture.switchBot()))}
      {control("close", "Close Session", () => fixture.close())}
    </View>
    <Text testID="status" class="text-sm text-foreground">{status()}</Text>
    <Text class="text-sm text-foreground">Cancel accepted is not terminal. A pending picker may remain open; dismiss it manually. A lost receipt must not trigger an automatic retry. Reopen this app for a new Session.</Text>
    <ScrollView class="flex-1"><Text testID="transcript" class="text-xs text-foreground">{transcript().join("\n\n")}</Text></ScrollView>
  </View>;
}

mount(() => <Window id="fixture" title="Library OS fixture" defaultSize={{ width: 1100, height: 800 }}><Fixture /></Window>);

import { View, mount, signal } from "nsh";
import { Button } from "../../src/ui/Button";
import { LibraryPage } from "../../src/features/library/LibraryPage";
import { openLibraryArtifact, receiveLibraryEvents } from "../../src/features/library/ports";
import { BOT, FakeClient, SESSION, artifact, attachment, botFile, card, deferred, fileRow } from "./fixtures";
import type { JsonObject } from "../../src/features/contracts";

function Fixture() {
  const client = new FakeClient(); const online = signal(true); let sequence = 0;
  client.online = online;
  client.extras = [fileRow(attachment()), fileRow(botFile())];
  let pending: ReturnType<typeof deferred<JsonObject>> | null = null;
  const holdSave = () => { client.botFileSaveReply = () => { pending = deferred<JsonObject>(); return pending.promise; }; };
  const quiet = () => {
    client.html = "<!doctype html><h1>Quiet report update</h1><p>Current version</p>";
    client.current = artifact(client.html, { title: "Quiet remote title", updatedAt: 3000 + sequence, rev: 2 + sequence });
    sequence++;
    receiveLibraryEvents(client, { session: SESSION, through: sequence, records: [{ sequence, kind: "artifact", botId: BOT, artifact: client.current }] });
  };
  return <View class="flex-1 min-h-0 bg-background">
    <View class="flex-row flex-wrap gap-2 p-2">
      <Button label="Fixture old card" onPress={() => { openLibraryArtifact(client, card()); }} />
      <Button label="Fixture quiet update" onPress={quiet} />
      <Button label="Fixture disconnect" onPress={() => online.set(false)} />
      <Button label="Fixture hold save" onPress={holdSave} />
      <Button label="Fixture finish cancellation" onPress={() => { pending?.resolve({ outcome: "cancelled", reason: "requestCancelled" }); pending = null; }} />
    </View>
    <LibraryPage client={client} />
  </View>;
}

mount(() => <Fixture />);

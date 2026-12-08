import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { RemotePage } from "../../src/features/remote/RemotePage";
import { Button } from "../../src/ui/Button";
import { FixtureClient } from "./fixtures";

function RemoteFixture() {
  const client = new FixtureClient();
  const scope = signal<string | null>("scope-1");
  const revision = signal(1);
  const mutations = signal(0);
  client.onMutation = () => mutations.update(value => value + 1);
  client.scope = scope;
  client.revision = revision;
  const bump = () => { client.value.revision += 1; revision.set(client.value.revision); };
  return <View class="flex-1 bg-background">
    <View class="flex-row flex-wrap gap-2 p-2">
      <Text class="text-sm text-muted-foreground">Remote 离线 fixture</Text>
      <Text class="text-sm text-muted-foreground">Fixture mutations: {mutations()}</Text>
      <Button label="Fixture: Unknown" onPress={() => { client.outcome = "unknown"; }} />
      <Button label="Fixture: signed out" onPress={() => { client.value.account.phase = "signedOut"; client.value.account.user = null; client.value.computers = []; scope.set("signed-out-scope"); bump(); }} />
      <Button label="Fixture: Host offline" onPress={() => { client.value.managed[0].online = false; bump(); }} />
      <Button label="Fixture: quota" onPress={() => { client.value.cloud.limit = 1; bump(); }} />
      <Button label="Fixture: read error" onPress={() => { client.reader = async () => { throw new Error("fixture"); }; bump(); }} />
      <Button label="Fixture: settled receipt" onPress={() => { client.receipt = { scope: scope()!, id: "receipt-1", outcome: "succeeded", message: "fixture" }; }} />
      <Button label="Fixture: long list" onPress={() => {
        const first = client.value.ssh.profiles[0];
        client.value.ssh.profiles = Array.from({ length: 200 }, (_, index) => ({ ...first, id: `fixture-${index}`, revision: `revision-${index}`, host: `fixture-${index}`, name: `Fixture SSH ${index}` }));
        client.value.ssh.status = Object.fromEntries(client.value.ssh.profiles.map(profile => [profile.id, { kind: "idle" as const }])); bump();
      }} />
    </View>
    <RemotePage client={client} />
  </View>;
}

mount(() => <Window id="remote-fixture" title="Remote fixture"><RemoteFixture /></Window>);

import { Text, View } from "nsh";
import { array, object, string, type FeatureClient } from "../contracts";
import { createRead } from "../requests";
import { Button } from "../../ui/Button";
import { localWorkflowPins, type WorkflowPinStore } from "./pins";

export function WorkflowPins(props: { client: FeatureClient; pins?: WorkflowPinStore; onOpen: (id: string) => void }) {
  const pins = props.pins ?? localWorkflowPins();
  const listing = createRead(props.client, "workflows", () => pins.ids().length ? {} : null);
  const rows = () => pins.ids().flatMap(id => { const summary = array(object(listing.value()).workflows).map(object).find(row => row.id === id); return summary ? [summary] : []; });
  return <If when={rows().length || pins.error() || listing.error()}><View testID="workflow-roster-pins" class="gap-1 border-b border-border p-2">
    <Text class="px-3 text-xs text-muted-foreground">本机置顶工作流</Text>
    <Each of={rows()} key={row => string(row.id)}>{row => <Button testID={`workflow-roster-pin-${string(row().id)}`} label={string(row().title)} variant="ghost" onPress={() => props.onOpen(string(row().id))} />}</Each>
    <If when={pins.error() || listing.error()}><Text role="alert" class="px-3 text-xs text-destructive">{pins.error() || listing.error()}</Text></If>
  </View></If>;
}

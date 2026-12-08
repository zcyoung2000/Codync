import { Text } from "nsh";
import { Tab, Tabs as BaseTabs } from "nsh/base";

export function Tabs(props: { label: string; value: string; items: { id: string; title: string }[]; onChange: (id: string) => void }) {
  return <BaseTabs accessibilityLabel={props.label} orientation="horizontal"
    class="flex-row gap-1 border-b border-border px-3" indicatorClass="bottom-0 h-0.5 bg-primary">
    <Each of={props.items}>{item => <Tab selected={props.value === item().id} onPress={() => props.onChange(item().id)}
      class="group min-h-9 items-center justify-center rounded-t-md px-3 py-2 hover:bg-muted active:bg-accent focus-visible:ring-2 focus-visible:ring-ring">
      <Text class="text-sm text-muted-foreground group-selected:text-foreground">{item().title}</Text>
    </Tab>}</Each>
  </BaseTabs>;
}

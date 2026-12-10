import { Text, View } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { Icon } from "./Icon";

export function Select(props: {
  label: string;
  value: string | null;
  items: { value: string; title: string; disabled?: boolean; group?: string }[];
  disabled?: boolean;
  onChange: (value: string | null) => void;
}) {
  return <View class="gap-1.5">
    <Text class="text-sm font-medium text-foreground">{props.label}</Text>
    <BaseSelect items={props.items} value={props.value} disabled={props.disabled}
      accessibilityLabel={props.label} onChange={({ value }) => props.onChange(value)} offset={4}
      popupClass="rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-md"
      itemClass="rounded-md px-3 py-2 text-sm text-popover-foreground focus:bg-accent hover:bg-accent disabled:opacity-40"
      trigger={<View class="min-h-8 flex-row items-center justify-between gap-3 rounded-md border border-input px-3 py-1.5 hover:bg-muted active:bg-accent focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40">
        <Text class="text-sm text-foreground">{props.items.find(item => item.value === props.value)?.title ?? props.value ?? "选择…"}</Text>
        <Icon name="down" />
      </View>}
    />
  </View>;
}

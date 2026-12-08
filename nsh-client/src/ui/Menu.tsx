import { Text, View } from "nsh";
import { Menu as BaseMenu, MenuItem } from "nsh/base";
import { Icon, type IconName } from "./Icon";

export function Menu(props: {
  label: string;
  icon?: IconName;
  items: { label: string; disabled?: boolean; onSelect: () => void }[];
}) {
  return <BaseMenu offset={4}
    popupClass="min-w-48 rounded-lg border border-border bg-popover p-1 shadow-lg"
    trigger={<View accessibilityLabel={props.label} desktop={{ windowDrag: false }} class="min-h-8 min-w-8 flex-row items-center justify-center gap-2 rounded-md px-2 hover:bg-muted active:bg-accent focus-visible:ring-2 focus-visible:ring-ring">
      <If when={props.icon}><Icon name={props.icon ?? "more"} /></If>
      <If when={!props.icon}><Text class="text-sm text-foreground">{props.label}</Text></If>
    </View>}
  >
    <Each of={props.items}>{item => <MenuItem disabled={item().disabled} onSelect={() => item().onSelect()}
      class="rounded-md px-3 py-2 hover:bg-accent focus:bg-accent active:bg-accent disabled:opacity-40">
      <Text class="text-sm text-popover-foreground">{item().label}</Text>
    </MenuItem>}</Each>
  </BaseMenu>;
}

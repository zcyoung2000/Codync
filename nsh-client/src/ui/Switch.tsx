import { Text } from "nsh";
import { Switch as BaseSwitch } from "nsh/base";

export function Switch(props: { label: string; checked: boolean; disabled?: boolean; onChange: (checked: boolean) => void }) {
  return <BaseSwitch checked={props.checked} disabled={props.disabled} accessibilityLabel={props.label}
    onChange={({ checked }) => props.onChange(checked)}
    class="min-h-8 flex-row items-center gap-3 rounded-md focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40"
    trackClass="w-9 rounded-full bg-secondary p-0.5 checked:bg-primary transition-colors duration-100 motion-reduce:transition-none"
    thumbClass="size-4 rounded-full bg-background shadow-sm checked:translate-x-4 transition-transform duration-150 motion-reduce:transition-none">
    <Text class="text-sm text-foreground">{props.label}</Text>
  </BaseSwitch>;
}

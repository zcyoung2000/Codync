import { Text } from "nsh";
import { Checkbox as BaseCheckbox } from "nsh/base";
import { Icon } from "./Icon";

export function Checkbox(props: { label: string; checked: boolean; disabled?: boolean; onChange: (checked: boolean) => void }) {
  return <BaseCheckbox checked={props.checked} disabled={props.disabled} accessibilityLabel={props.label}
    onChange={({ checked }) => props.onChange(checked)}
    class="min-h-8 flex-row items-center gap-2 rounded-md focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40"
    indicatorClass="size-4 items-center justify-center rounded-sm border border-input bg-background checked:bg-accent transition-colors duration-100"
    indicator={<If when={props.checked}><Icon name="check" /></If>}>
    <Text class="text-sm text-foreground">{props.label}</Text>
  </BaseCheckbox>;
}

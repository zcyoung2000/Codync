import type { JSX } from "nsh";
import { Text } from "nsh";
import { Button as BaseButton } from "nsh/base";

export function Button(props: {
  children?: JSX.Element;
  label?: string;
  variant?: "primary" | "secondary" | "ghost" | "danger";
  selected?: boolean;
  disabled?: boolean;
  busy?: boolean;
  onPress?: () => void;
  onMouseEnter?: () => void;
  testID?: string;
  iconOnly?: boolean;
}) {
  return <BaseButton
    testID={props.testID}
    accessibilityLabel={props.label}
    selected={props.selected}
    disabled={props.disabled}
    busy={props.busy}
    onPress={props.onPress}
    onMouseEnter={props.onMouseEnter}
    class={`min-h-8 flex-row items-center justify-center gap-2 rounded-md px-3 py-1.5 focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40 motion-reduce:transition-none transition-colors duration-100 ${
      props.variant === "primary" ? "bg-primary hover:bg-primary/90 active:bg-primary/80" :
      props.variant === "danger" ? "bg-destructive hover:bg-destructive/90 active:bg-destructive/80" :
      props.variant === "ghost" ? "hover:bg-muted active:bg-accent selected:bg-accent" :
      "bg-secondary hover:bg-accent active:bg-accent selected:bg-accent"
    }`}
  >
    <If when={props.label && !props.iconOnly}><Text class={`text-sm ${props.variant === "primary" ? "text-primary-foreground" : props.variant === "danger" ? "text-destructive-foreground" : "text-foreground"}`}>{props.label}</Text></If>
    {props.children}
  </BaseButton>;
}

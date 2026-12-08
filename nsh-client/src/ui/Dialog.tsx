import type { JSX } from "nsh";
import { Text, View } from "nsh";
import { Dialog as BaseDialog } from "nsh/base";

export function Dialog(props: {
  title: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children?: JSX.Element;
  footer?: JSX.Element;
}) {
  return <BaseDialog open={props.open} onOpenChange={({ open }) => props.onOpenChange(open)}
    accessibilityLabel={props.title} animation="fade" backdropClass="bg-transparent"
    class="m-auto w-[520px] max-w-full max-h-[90%] gap-4 rounded-lg border border-border bg-popover p-5 shadow-lg">
    <Text role="header" class="text-base font-semibold text-popover-foreground">{props.title}</Text>
    {props.children}
    <View class="flex-row justify-end gap-2">{props.footer}</View>
  </BaseDialog>;
}

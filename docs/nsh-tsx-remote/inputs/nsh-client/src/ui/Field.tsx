import { Text, View } from "nsh";
import { Input as BaseInput } from "nsh/base";

export function Field(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  description?: string;
  error?: string;
  disabled?: boolean;
  readonly?: boolean;
  multiline?: boolean;
  masked?: boolean;
  onSubmit?: () => void;
  testID?: string;
}) {
  return <View class="gap-1.5">
    <Text class="text-sm font-medium text-foreground">{props.label}</Text>
    <BaseInput accessibilityLabel={props.label} testID={props.testID} value={props.value}
      onChange={({ value }) => props.onChange(value)} placeholder={props.placeholder}
      disabled={props.disabled} readonly={props.readonly} multiline={props.multiline} masked={props.masked}
      autoCorrect={false} onSubmit={props.onSubmit} submitBehavior={props.multiline ? "newline" : "submit"}
      class={`min-h-8 rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40 ${props.multiline ? "min-h-24" : ""}`}
    />
    <If when={props.description}><Text class="text-xs text-muted-foreground">{props.description}</Text></If>
    <If when={props.error}><Text role="alert" class="text-xs text-destructive">{props.error}</Text></If>
  </View>;
}

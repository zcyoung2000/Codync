import { cleanup, effect, signal, Text, untracked, View } from "nsh";
import { Speech } from "nsh-extra";
import { Button } from "../../ui/Button";
import { DictationController, type DictationBinding } from "./dictation";

export function DictationButton(props: { binding: DictationBinding; language?: string }) {
  const revision = signal(0);
  const controller = new DictationController(Speech, { read: () => props.binding.read(), replace: (expected, text) => props.binding.replace(expected, text) }, () => revision.update(value => value + 1));
  const state = () => { revision(); return controller; };
  void controller.initialize();
  effect(() => { props.binding.read(); untracked(() => controller.synchronize()); });
  cleanup(() => controller.dispose());
  return <View class="gap-1">
    <If when={state().available}><Button label={state().active || state().starting ? "结束听写" : "听写"} variant="ghost" disabled={!props.binding.read().enabled} onPress={() => { if (state().active || state().starting) controller.stop(); else controller.start(props.language); }} /></If>
    <If when={state().notice}><Text role="summary" class="text-xs text-muted-foreground">{state().notice}</Text></If>
  </View>;
}

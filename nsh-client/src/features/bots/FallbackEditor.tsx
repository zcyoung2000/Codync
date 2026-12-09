import { computed, effect, signal, Text, View } from "nsh";
import { array, object, string, type FeatureClient, type JsonObject } from "../contracts";
import { createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Select } from "../../ui/Select";
import { botFallbackChoices, pickBotFallback } from "./fallbacks";
import { botModels, withBotModel, withBotModelOption } from "./models";

export function FallbackEditor(props: {
  client: FeatureClient;
  draft: () => JsonObject;
  hello: () => JsonObject;
  field?: "fallbacks" | "threadFallbacks";
  index: number;
  blocked: () => boolean;
  onChange: (expected: JsonObject, next: JsonObject) => void;
}) {
  const field = () => props.field ?? "fallbacks";
  const current = () => object(array(props.draft()[field()])[props.index]);
  const fallbackDraft = () => {
    const draft = props.draft();
    if (field() === "fallbacks") return draft;
    const head = object(draft.threadAgent);
    return { ...draft, backend: head.backend ?? null, loginProfile: head.loginProfile ?? null, fallbacks: array(draft.threadFallbacks) };
  };
  const own = signal<JsonObject | null>(null);
  let expected = current();
  effect(() => {
    const row = current();
    if (row !== expected) { expected = row; own.set(null); }
  });
  const login = computed(() => JSON.stringify([string(current().backend), string(current().loginProfile) || null]));
  const models = createRead(props.client, "agentModels", () => {
    const [backend, loginProfile] = JSON.parse(login()) as [string, string | null];
    return backend && backend !== "custom" ? { backend, loginProfile } : null;
  });
  const picker = () => botModels(current(), object(models.value()));
  const update = (next: JsonObject) => {
    if (props.blocked()) return;
    const previous = current();
    expected = next;
    props.onChange(previous, next);
  };
  return <View class="gap-2">
    <Select label={`降级 Agent ${props.index + 1}`} value={login()} disabled={props.blocked()}
      items={botFallbackChoices(props.hello(), fallbackDraft(), props.index, own()).map(choice => ({ value: choice.value, title: choice.title }))}
      onChange={value => {
        if (!value || value === login() || props.blocked()) return;
        const result = pickBotFallback(fallbackDraft(), props.hello(), props.index, value, own());
        if (result) { own.set(result.own); update(result.step); }
      }} />
    <Select label="降级模型" value={picker().value} items={picker().choices} disabled={props.blocked()}
      onChange={value => { if (value !== null) update(withBotModel(current(), object(models.value()), value)); }} />
    <Each of={picker().options}>{option => <Select label={option().name} value={option().value} items={option().items} disabled={props.blocked()}
      onChange={value => { if (value !== null) update(withBotModelOption(current(), option(), value)); }} />}</Each>
    <If when={current().backend === "custom" && current().command}><Text class="text-xs text-muted-foreground">命令：{string(current().command)}</Text></If>
    <If when={models.loading()}><Text class="text-xs text-muted-foreground">正在读取模型…</Text></If>
    <If when={current().backend !== "custom" && (models.error() || object(models.value()).error)}><Text role="alert" class="text-sm text-destructive">{models.error() || string(object(models.value()).error)}</Text>
      <Button label="重读模型目录" disabled={!props.client.online() || models.loading()} onPress={() => void models.refresh()} /></If>
  </View>;
}

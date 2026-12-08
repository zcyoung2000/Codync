import { cleanup, effect, Scroll, signal, Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { string, type FeatureClient, type JsonObject, type MutationResult } from "../contracts";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";

type Attempt = { state: "idle" | "pending" | MutationResult["outcome"]; message: string };
type Ledger = { attempt: Attempt; listeners: Set<(value: Attempt) => void> };
const ledgers = new WeakMap<FeatureClient, Map<string, Ledger>>();

export function RoutineWebhookPanel(props: { client: FeatureClient; botId: string; routine: JsonObject; onClose: () => void }) {
  let targets = ledgers.get(props.client);
  if (!targets) { targets = new Map(); ledgers.set(props.client, targets); }
  const targetKey = JSON.stringify([props.botId, props.routine.id]);
  let ledger = targets.get(targetKey);
  if (!ledger) { ledger = { attempt: { state: "idle", message: "" }, listeners: new Set() }; targets.set(targetKey, ledger); }
  const retained = ledger;
  const attempt = signal<Attempt>(retained.attempt);
  retained.listeners.add(attempt.set);
  const value = signal<JsonObject | null>(null);
  const reveal = signal(false);
  const changed = signal(false);
  const initial = JSON.stringify(props.client.context?.() ?? null);
  let alive = true;
  effect(() => { if (JSON.stringify(props.client.context?.() ?? null) !== initial) { changed.set(true); value.set(null); reveal.set(false); } });
  cleanup(() => { alive = false; value.set(null); reveal.set(false); retained.listeners.delete(attempt.set); });
  const blocked = () => changed() || !props.client.online() || !props.client.routineWebhook || !props.client.context?.()?.mainChat || ["pending", "unknown"].includes(attempt().state);
  const update = (next: Attempt) => { retained.attempt = next; for (const listener of retained.listeners) listener(next); };
  const load = async (rotate: boolean) => {
    if (blocked()) return;
    if (rotate) {
      const answer = await AlertDialog.show({ title: "替换 Webhook 密钥？", description: "旧密钥会停止工作，发送方需要更新。", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "rotate", label: "替换密钥", role: "destructive" }] });
      if (answer.action !== "rotate" || !alive || blocked() || JSON.stringify(props.client.context?.() ?? null) !== initial) return;
    }
    update({ state: "pending", message: rotate ? "正在等待原密钥轮换请求。" : "正在读取原 Routine 的 Webhook。" });
    value.set(null); reveal.set(false);
    let result: MutationResult;
    try {
      result = await props.client.routineWebhook!({ botId: props.botId, id: string(props.routine.id), rotate }, received => {
        if (!alive || changed() || JSON.stringify(props.client.context?.() ?? null) !== initial) return false;
        value.set(received); return true;
      });
    } catch { result = { id: "", outcome: "unknown", message: "Webhook 交付中断，结果未知；不会自动重复读取或轮换。" }; }
    update({ state: result.outcome, message: result.message });
  };
  return <Dialog title={`Webhook · ${string(props.routine.name)}`} open onOpenChange={open => { if (!open) props.onClose(); }} footer={<Button label="关闭 Webhook" onPress={props.onClose} />}>
    <Scroll testID="routine-webhook-fields" class="min-h-0 shrink max-h-[340px]" contentClass="gap-3">
    <Text class="text-sm text-muted-foreground">仅访问已保存的 Webhook/event Routine。密钥只保留在本窗口；不会自动打开地址或发送请求。</Text>
    <View class="flex-row flex-wrap gap-2"><Button label="读取 Webhook" testID="routine-webhook-read" disabled={blocked()} onPress={() => void load(false)} /><Button label="替换 Webhook 密钥…" testID="routine-webhook-rotate" disabled={blocked() || !value()} onPress={() => void load(true)} /></View>
    <If when={value()}><View class="gap-3">
      <Field label={value()?.url ? "公开 URL" : "本机 URL"} testID="routine-webhook-url" value={string(value()?.url ?? value()?.localUrl)} readonly onChange={() => {}} />
      <Field label="Webhook 密钥" testID="routine-webhook-key" value={reveal() ? string(value()?.key) : "••••••••••••••••"} readonly onChange={() => {}} />
      <Button label={reveal() ? "隐藏 Webhook 密钥" : "显示 Webhook 密钥"} testID="routine-webhook-reveal" onPress={() => reveal.update(current => !current)} />
      <Text class="text-xs text-muted-foreground">{value()?.url ? "使用 Authorization: Bearer <key> 发送 POST。公开投递经过 Codync Cloud，Cloud 可读取内容。" : value()?.needsAccount === true ? "本机尚未关联账户，目前只有本机地址。" : "Cloud 未连接，目前只有本机地址。"}</Text>
    </View></If>
    <If when={attempt().message}><Text role={attempt().state === "unknown" || attempt().state === "failed" ? "alert" : "summary"} class="text-sm text-foreground">{attempt().message}</Text></If>
    <If when={changed()}><Text role="alert" class="text-sm text-destructive">目标身份已变化，旧凭据已清除。请关闭此窗口。</Text></If>
    </Scroll>
  </Dialog>;
}

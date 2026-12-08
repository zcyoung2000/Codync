import { cleanup, computed, Scroll, signal, Text, View } from "nsh";
import type { AppStore } from "../../app/store";
import { mutationScope, sameValue } from "../../app/protocol";
import { object, string, type JsonObject } from "../contracts";
import { createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { selectedThreadModel, threadModelChoices, threadModelOptions, threadModelRequest } from "./thread-model";

export function ThreadModelEditor(props: { store: AppStore; botId: string; taskId: string; onClose: () => void }) {
  const captured = selectedThreadModel(props.store, props.botId, props.taskId);
  const id = signal<string | null>(captured?.model.id ?? null);
  const customId = signal(captured?.model.id ?? "");
  const options = signal(JSON.stringify(captured?.model.options ?? {}, null, 2));
  const custom = signal(false);
  const advanced = signal(false);
  const pending = signal(false);
  const message = signal("");
  const failure = signal("");
  const accepted = signal<JsonObject | null>(null);
  const scope = mutationScope("setThreadModel", { botId: props.botId });
  let disposed = false;
  cleanup(() => { disposed = true; });
  const current = () => {
    const next = selectedThreadModel(props.store, props.botId, props.taskId);
    return next && captured && next.identity === captured.identity && next.backend === captured.backend && next.loginProfile === captured.loginProfile ? next : null;
  };
  const readable = computed(() => !!current());
  const hello = createRead(props.store.feature, "hello", () => readable() ? {} : null);
  const catalog = createRead(props.store.feature, "agentModels", (): JsonObject | null => {
    if (!readable() || !captured?.backend || captured.backend === "custom") return null;
    return captured.loginProfile === null ? { backend: captured.backend } : { backend: captured.backend, loginProfile: captured.loginProfile };
  });
  const unknown = () => props.store.mutationReceipts().find(receipt => receipt.scope === scope && receipt.outcome === "unknown");
  const modelId = () => custom() ? customId() || null : id();
  const requested = () => captured ? threadModelRequest(captured, modelId(), options()) : null;
  const validation = () => { try { requested(); return ""; } catch (error) { return String(error); } };
  const blocked = () => !current() || pending() || !!unknown() || hello.loading() || object(hello.value()).threadModel !== true;
  const unchanged = () => { try { const body = requested(); return sameValue(body?.model, current()?.model) || sameValue(body, accepted()); } catch { return true; } };
  const parsedOptions = (): JsonObject => { try { return object(JSON.parse(options())); } catch { return {}; } };
  const choose = (value: string | null) => {
    if (!value) return;
    if (value === "custom") { customId.set(id() ?? ""); custom.set(true); return; }
    custom.set(false);
    const next = value === "default" ? null : value.slice("model:".length);
    if (next !== id()) { id.set(next); options.set("{}"); }
  };
  const submit = async () => {
    props.store.tick();
    const latest = current();
    if (blocked() || !latest || !captured) return;
    if (!sameValue(latest.model, captured.model) && !sameValue(latest.model, object(accepted()).model)) {
      failure.set("Host 的模型设置已变化；草稿保留。请关闭后重新打开核对，本次未提交。"); return;
    }
    let body: JsonObject;
    try { body = threadModelRequest(captured, modelId(), options()); } catch (error) { failure.set(String(error)); return; }
    if (unchanged()) return;
    pending.set(true); failure.set(""); message.set("");
    try {
      const result = await props.store.feature.mutate("setThreadModel", body, "切换线程模型");
      if (disposed) return;
      if (result.outcome === "succeeded") { accepted.set(body); message.set(result.message); }
      else failure.set(result.message);
      props.store.notify(result.message);
    } catch (error) {
      if (!disposed) failure.set(`原请求结果未确认，没有自动重发。${String(error)}`);
    } finally { if (!disposed) pending.set(false); }
  };
  return <Dialog title="线程模型与选项" open onOpenChange={open => { if (!open && !pending()) props.onClose(); }} footer={<>
    <Button label="关闭" testID="thread-model-close" disabled={pending()} onPress={props.onClose} />
    <Button label="应用到此线程" testID="thread-model-apply" variant="primary" busy={pending()} disabled={blocked() || !!validation() || unchanged()} onPress={() => void submit()} />
  </>}>
    <Scroll testID="thread-model-fields" class="max-h-[250px] min-h-0" contentClass="gap-3">
      <Text class="line-clamp-2 text-sm font-medium text-popover-foreground">{captured?.title ?? "线程不可编辑"}</Text>
      <Text class="text-xs text-muted-foreground">仅修改此线程；不切换 Agent、登录身份或 Bot 设置。运行中的 Agent 可能在本轮之后才重新配置。</Text>
      <If when={current()} else={<Text role="alert" class="text-sm text-destructive">线程目标、权限或身份已变化；草稿保留，本次不会提交。关闭后重新打开以核对。</Text>}>
        <Text testID="thread-model-observed" class="line-clamp-2 text-xs text-muted-foreground">{`Host 当前模型：${current()?.model.id ?? "Agent 默认模型"} · ${current()?.backend || "自定义 Agent"}`}</Text>
      </If>
      <If when={hello.loading()}><Text class="text-sm text-muted-foreground">正在读取 Host 模型切换能力…</Text></If>
      <If when={hello.error() || !hello.loading() && object(hello.value()).threadModel !== true}><Text role="alert" class="text-sm text-destructive">{hello.error() || "Host 尚未明确支持线程模型切换，本次不能提交。"}</Text></If>
      <Select label="线程模型" value={custom() ? "custom" : id() === null ? "default" : `model:${id()}`} items={threadModelChoices(catalog.value(), id())} disabled={blocked()} onChange={choose} />
      <If when={custom()}><Field label="模型 ID" testID="thread-model-id" value={customId()} disabled={blocked()} onChange={value => { customId.set(value); options.set("{}"); }} description="由当前 Agent 解释模型 ID；留空使用 Agent 默认模型。" /></If>
      <If when={catalog.loading() || catalog.error() || string(object(catalog.value()).error)}><Text class="text-xs text-muted-foreground">{catalog.loading() ? "正在读取当前 Agent 的模型列表…" : catalog.error() || string(object(catalog.value()).error)}</Text></If>
      <Each of={threadModelOptions(catalog.value(), modelId())}>{option => <Select label={option().name} value={typeof parsedOptions()[option().id] === "string" ? `value:${string(parsedOptions()[option().id])}` : "default"} disabled={blocked() || !!validation()}
        items={[{ value: "default", title: option().defaultValue === null ? "Agent 默认值" : `Agent 默认值（${option().defaultValue}）` }, ...option().values,
          ...typeof parsedOptions()[option().id] === "string" && !option().values.some(item => item.value === `value:${string(parsedOptions()[option().id])}`) ? [{ value: `value:${string(parsedOptions()[option().id])}`, title: `${string(parsedOptions()[option().id])}（保留当前值）` }] : []]}
        onChange={value => {
          if (!value) return;
          const entries = Object.entries(parsedOptions()).filter(([key]) => key !== option().id);
          if (value !== "default") entries.push([option().id, value.slice("value:".length)]);
          options.set(JSON.stringify(Object.fromEntries(entries), null, 2));
        }} />}</Each>
      <Button label={advanced() ? "收起选项映射" : "编辑完整选项映射…"} testID="thread-model-advanced" variant="ghost" disabled={pending()} onPress={() => advanced.update(value => !value)} />
      <If when={advanced()}><Field label="模型选项 JSON" testID="thread-model-options" value={options()} onChange={options.set} multiline disabled={blocked()} description="仅允许字符串映射；保留未列出的当前选项。更换模型会清空旧模型选项。" error={validation()} /></If>
      <If when={!advanced() && validation()}><Text role="alert" class="text-xs text-destructive">{validation()}</Text></If>
    </Scroll>
    <If when={custom()}><Text testID="thread-model-requested" class="line-clamp-2 text-xs text-muted-foreground">{`待提交模型：${modelId() ?? "Agent 默认模型"}`}</Text></If>
    <If when={message()}><Text testID="thread-model-receipt" role="summary" class="text-sm text-popover-foreground">{message()}</Text></If>
    <If when={failure() || unknown()}><View class="gap-1"><Text testID="thread-model-error" role="alert" class="text-sm text-destructive">{failure() || unknown()?.message}</Text><If when={unknown()}><Text class="text-xs text-muted-foreground">原请求保留且该 Bot 继续锁定。刷新、关闭窗口或切换线程都不会确认成功或重发。</Text></If></View></If>
  </Dialog>;
}

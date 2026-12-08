import { cleanup, computed, effect, Scroll, signal, Text } from "nsh";
import { string, type FeatureClient, type JsonObject } from "../contracts";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { ExtensionActions } from "./actions";
import { connectorSourceEdit } from "./source";

export function ConnectorSourceEditor(props: { client: FeatureClient; original: JsonObject; actions: ExtensionActions; blocked: () => boolean; onClose: () => void; onSaved: () => Promise<void> }) {
  const name = signal(string(props.original.name));
  const description = signal(string(props.original.description));
  const source = signal(string(props.original[props.original.kind === "remote" ? "url" : "command"]));
  const args = signal(""); const patch = signal(""); const reveal = signal(false);
  const initial = JSON.stringify(props.client.context?.() ?? null);
  const changed = signal(false);
  let alive = true;
  effect(() => { if (JSON.stringify(props.client.context?.() ?? null) !== initial) { changed.set(true); patch.set(""); args.set(""); reveal.set(false); } });
  cleanup(() => { alive = false; patch.set(""); args.set(""); });
  const prepared = computed(() => {
    try { return { body: connectorSourceEdit(props.original, { name: name(), description: description(), source: source(), args: args(), patch: patch() }), error: "" }; }
    catch (error) { return { body: null, error: error instanceof Error ? error.message : "配置预检失败。" }; }
  });
  const save = async () => {
    const body = prepared().body;
    if (!body || props.blocked() || changed()) return;
    const saved = await props.actions.edit(body);
    patch.set(""); args.set(""); reveal.set(false);
    if (alive && saved && !changed()) {
      props.onClose();
      try { await props.onSaved(); } catch { props.client.notify("保存已确认，但列表刷新失败；请手动刷新，不要重复保存。"); }
    }
  };
  return <Dialog title={`编辑源配置 · ${string(props.original.name)}`} open onOpenChange={open => { if (!open) props.onClose(); }} footer={<>
    <Button label="关闭" onPress={props.onClose} /><Button label="保存源配置" testID="connector-source-save" disabled={props.blocked() || changed() || !prepared().body} onPress={() => void save()} />
  </>}>
    <Scroll testID="connector-source-fields" class="min-h-0 shrink max-h-[320px]" contentClass="gap-3">
      <Text class="text-sm text-muted-foreground">现有参数和配置值不会读回。留空保留；JSON 中 null 删除指定键。配置保存后验证可能失败，结果未知时不会重试。</Text>
      <Field label="名称" value={name()} onChange={name.set} testID="connector-source-name" disabled={props.blocked() || changed()} />
      <Field label="说明" value={description()} onChange={description.set} disabled={props.blocked() || changed()} />
      <Field label={props.original.kind === "remote" ? "源 URL" : "源命令"} value={source()} onChange={source.set} testID="connector-source-target" disabled={props.blocked() || changed()} />
      <If when={props.original.kind === "local"}><Field label="参数变更（JSON）" testID="connector-source-args" value={args()} onChange={args.set} description="留空或 null 保留；[] 清空。现有参数没有读取。" disabled={props.blocked() || changed()} /></If>
      <Button label={reveal() ? "隐藏配置变更" : "编辑配置变更"} onPress={() => reveal.update(value => !value)} disabled={props.blocked() || changed()} />
      <If when={reveal()}><Field label={props.original.kind === "remote" ? "请求头变更（JSON）" : "环境变量变更（JSON）"} testID="connector-source-patch" value={patch()} onChange={patch.set} multiline disabled={props.blocked() || changed()} description={props.original.kind === "remote" ? "改变 URL 时必须提供完整替换头；{} 清空。OAuth Authorization 由 Host 管理。" : "只写本次变更；例如 null 删除一个键。"} /></If>
      <If when={prepared().error}><Text role="alert" class="text-sm text-destructive">{prepared().error}</Text></If>
      <If when={changed()}><Text role="alert" class="text-sm text-destructive">会话身份已变化，旧配置草稿已封锁。请关闭后从当前列表重新打开。</Text></If>
    </Scroll>
  </Dialog>;
}

import { cleanup, effect, openUrl, signal, Text, View } from "nsh";
import { string, type FeatureClient, type JsonObject } from "../contracts";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { ExtensionActions } from "./actions";

export function ConnectorSignIn(props: { client: FeatureClient; item: JsonObject; actions: ExtensionActions; blocked: () => boolean; onClose: () => void; onRefresh: () => Promise<void> }) {
  const flow = signal<JsonObject | null>(null);
  const initial = JSON.stringify(props.client.context?.() ?? null);
  const changed = signal(false);
  let alive = true;
  effect(() => { if (JSON.stringify(props.client.context?.() ?? null) !== initial) { changed.set(true); flow.set(null); } });
  cleanup(() => { alive = false; flow.set(null); });
  const start = async () => {
    if (props.blocked() || changed()) return;
    flow.set(null);
    await props.actions.signIn(string(props.item.id), value => {
      if (!alive || changed() || JSON.stringify(props.client.context?.() ?? null) !== initial) return false;
      flow.set(value); return true;
    });
  };
  return <Dialog title={`登录 Connector · ${string(props.item.name)}`} open onOpenChange={open => { if (!open) props.onClose(); }} footer={<Button label="关闭登录窗口" onPress={props.onClose} />}>
    <Text class="text-sm text-muted-foreground">这是本地 Host 的登录流程。Host 处理回调与设备码轮询；启动流程不代表登录完成。关闭窗口不会自动重发。</Text>
    <If when={!flow()}><Button label="开始 Connector 登录" testID="connector-oauth-start" disabled={props.blocked() || changed() || !props.client.connectorOauth || !props.client.context?.()} onPress={() => void start()} /></If>
    <If when={flow()}><View class="gap-3">
      <Text role="summary" class="text-sm text-foreground">登录流程已启动，尚未确认登录完成。</Text>
      <If when={flow()?.code}><Field label="一次性设备码" testID="connector-oauth-code" value={string(flow()?.code)} readonly onChange={() => {}} /></If>
      <Button label="打开 Connector 登录页" testID="connector-oauth-open" disabled={changed()} onPress={() => {
        const value = flow();
        if (value && !changed() && JSON.stringify(props.client.context?.() ?? null) === initial) void openUrl(string(value.url)).catch(() => props.client.notify("登录页未能打开；没有重新启动登录流程。"));
      }} />
      <Button label="完成后刷新登录状态" testID="connector-oauth-refresh" disabled={changed() || !props.client.online()} onPress={() => void props.onRefresh()} />
    </View></If>
    <If when={changed()}><Text role="alert" class="text-sm text-destructive">会话已变化，一次性登录信息已清除。请关闭窗口。</Text></If>
  </Dialog>;
}

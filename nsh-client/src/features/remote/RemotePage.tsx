import { cleanup, effect, openUrl, signal, Text, untracked, View } from "nsh";
import { Button } from "../../ui/Button";
import { Empty } from "../../ui/Content";
import { Tabs } from "../../ui/Tabs";
import type { RemoteClient } from "./contract";
import { RemoteController } from "./controller";
import { AccountPanel } from "./AccountPanel";
import { ManagedPanel } from "./ManagedPanel";
import { SSHPanel } from "./SSHPanel";
import { CloudPanel } from "./CloudPanel";
import { safeWebUrl } from "./model";

export type PanelProps = { state: () => RemoteController };

export function RemotePage(props: { client: RemoteClient; unavailable?: string }) {
  return <View class="flex-1 min-w-0">
    <If when={props.unavailable}><Empty title="远程连接暂不可用" description={props.unavailable} /></If>
    <If when={!props.unavailable && props.client.scope() === null}><Empty title="正在初始化远程会话…" description="本机远程会话建立后即可登录；无需选择 Bot。" /></If>
    <Each of={props.unavailable || props.client.scope() === null ? [] : [props.client.scope()!]}>{scope => <RemoteWorkspace client={props.client} scope={scope()} />}</Each>
  </View>;
}

function RemoteWorkspace(props: { client: RemoteClient; scope: string }) {
  const revision = signal(0);
  const model = new RemoteController(props.client, () => revision.update(value => value + 1));
  const state = () => { revision(); return model; };
  const tab = signal("account");
  const now = signal(Date.now());
  const timer = setInterval(() => { now.set(Date.now()); model.expire(Date.now()); }, 1000);
  cleanup(() => { clearInterval(timer); model.dispose(); });
  effect(() => {
    props.client.scope();
    props.client.revision();
    untracked(() => { model.observe(); if (model.scope === props.scope) void model.refresh(); });
  });
  effect(() => {
    revision();
    untracked(() => {
      const browser = model.takeBrowser();
      if (!browser) return;
      if (!safeWebUrl(browser.url)) { model.notice = "登录地址无效，未打开浏览器。请取消登录后重试。"; revision.update(value => value + 1); return; }
      void openUrl(browser.url).then(result => {
        if (model.scope === props.client.scope() && !result.opened) { model.notice = "系统未能打开登录页面，请取消登录后重试。"; revision.update(value => value + 1); }
      }).catch(() => {
        if (model.scope === props.client.scope()) { model.notice = "无法打开登录页面，请取消登录后重试。"; revision.update(value => value + 1); }
      });
    });
  });
  return <View class="flex-1 min-w-0">
    <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-3 border-b border-border px-5">
      <Text role="header" class="flex-1 text-base font-semibold text-foreground">远程连接与账户</Text>
      <Button label="刷新远程状态" testID="remote-refresh" disabled={state().loading} onPress={() => void model.refresh()} />
    </View>
    <Tabs label="远程连接页面" value={tab()} onChange={tab.set} items={[{ id: "account", title: "账户" }, { id: "managed", title: "电脑访问" }, { id: "ssh", title: "SSH" }, { id: "cloud", title: "Codync Cloud" }]} />
    <If when={state().error}><Text role="alert" class="px-5 py-3 text-sm text-destructive">{state().error}</Text></If>
    <If when={state().notice}><Text class="px-5 py-2 text-sm text-foreground">{state().notice}</Text></If>
    <If when={state().lock()?.unknown}>
      <View class="gap-2 border-b border-border px-5 py-3">
        <Text role="alert" class="text-sm text-destructive">上次操作结果未知，没有自动重发。</Text>
        <If when={state().lock()?.receiptId} else={<Text class="text-sm text-muted-foreground">未获得可靠回执编号；请由会话服务核对原操作，防重锁继续保留。</Text>}>
          <Button label="核对原操作回执" disabled={state().detailLoading} onPress={() => void model.reconcile()} />
        </If>
      </View>
    </If>
    <If when={state().view} else={<Empty title={state().loading ? "正在读取远程状态…" : "远程状态不可用"} description="刷新会重新读取状态，不会重发操作。" />}>
      <If when={tab() === "account"}><AccountPanel state={state} /></If>
      <If when={tab() === "managed"}><ManagedPanel state={state} now={now} /></If>
      <If when={tab() === "ssh"}><SSHPanel state={state} /></If>
      <If when={tab() === "cloud"}><CloudPanel state={state} /></If>
    </If>
  </View>;
}

import { cleanup, effect, openUrl, signal, Text, untracked, View } from "nsh";
import { Button } from "../../ui/Button";
import { Empty } from "../../ui/Content";
import { Tabs } from "../../ui/Tabs";
import type { RemoteSessionClient, RemoteReceipt } from "./session-contract";
import { RemoteController } from "./controller";
import { AccountPanel } from "./AccountPanel";
import { ManagedPanel } from "./ManagedPanel";
import { SSHPanel } from "./SSHPanel";
import { CloudPanel } from "./CloudPanel";
import { safeWebUrl } from "./model";

export type PanelProps = { state: () => RemoteController };

export function RemotePage(props: { client: RemoteSessionClient; status?: () => "disabled" | "notStarted" | "starting" | "active" | "failed" | "closed"; activationError?: string; onActivate?: () => void; unavailable?: string }) {
  const status = () => props.status?.() ?? (props.client.scope() === null ? "notStarted" : "active");
  return <View class="flex-1 min-w-0">
    <If when={props.unavailable}><Empty title="远程连接暂不可用" description={props.unavailable} /></If>
    <If when={!props.unavailable && props.client.scope() === null && status() === "disabled"}><Empty title="远程账户服务已关闭" description="当前版本不会恢复账户或连接 Cloud；Remote 生命周期与界面已接线，但服务启动仍由发行策略关闭。" /></If>
    <If when={!props.unavailable && props.client.scope() === null && status() === "notStarted"}>
      <Empty title="远程服务默认关闭" description="只有你显式启用后，才会恢复账户并刷新远程电脑状态；页面读取不会启动服务。">
        <Button label="启用远程账户与服务" variant="primary" disabled={!props.onActivate} onPress={() => props.onActivate?.()} />
      </Empty>
    </If>
    <If when={!props.unavailable && props.client.scope() === null && status() === "starting"}><Empty title="正在初始化远程会话…" description="正在等待本机 Remote 会话发布可信身份范围；此时不会提交页面操作。" /></If>
    <If when={!props.unavailable && props.client.scope() === null && (status() === "failed" || status() === "closed")}>
      <Empty title={status() === "closed" ? "远程会话已关闭" : "远程会话不可用"} description={props.activationError || "当前没有可用的 Remote 身份范围；不会自动重试或恢复账户。"} />
    </If>
    <Each of={props.unavailable || props.client.scope() === null ? [] : [props.client.scope()!]}>{scope => <RemoteWorkspace client={props.client} scope={scope()} />}</Each>
  </View>;
}

function RemoteWorkspace(props: { client: RemoteSessionClient; scope: string }) {
  const revision = signal(0);
  const model = new RemoteController(props.client, () => revision.update(value => value + 1));
  const state = () => { revision(); return model; };
  const receipts = () => { revision(); return props.client.lifecycle().receipts.filter(receipt => (receipt.acknowledgement === "retained" || receipt.acknowledgement === "unconfirmed") && (receipt.outcome === "succeeded" || receipt.outcome === "failed" || receipt.outcome === "notSent")); };
  const tab = signal("account");
  const now = signal(Date.now());
  const timer = setInterval(() => { now.set(Date.now()); model.expire(Date.now()); }, 1000);
  cleanup(() => { clearInterval(timer); model.dispose(); });
  effect(() => {
    props.client.scope();
    props.client.revision();
    untracked(() => { model.observe(); revision.update(value => value + 1); if (model.scope === props.scope) void model.refresh(); });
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
  const acknowledge = async (receipt: RemoteReceipt) => {
    if (!props.client.consumeReceipt(receipt.scope, receipt.id)) { model.notice = "当前原生状态不允许消费此回执。"; revision.update(value => value + 1); return; }
    const acknowledged = await props.client.acknowledgeReceipt(receipt.scope, receipt.id);
    model.notice = acknowledged ? "终态回执已由原生 durable ledger 确认清除。" : "原生 ACK 未确认；回执仍保留，未自动重试。";
    revision.update(value => value + 1);
  };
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
    <If when={state().lock()?.waiting}><Text role="summary" class="border-b border-border px-5 py-3 text-sm text-muted-foreground">原操作仍由 durable ledger 保留；在得到准确终态前禁止重复提交。</Text></If>
    <If when={state().lock()?.acknowledgementUnconfirmed}><Text role="alert" class="border-b border-border px-5 py-3 text-sm text-destructive">终态已验证，但 durable ACK 未确认；当前作用域保持锁定，未自动重试 ACK。</Text></If>
    <Each of={receipts()}>{receipt => <View class="flex-row flex-wrap items-center gap-3 border-b border-border px-5 py-2">
      <Text class="min-w-0 flex-1 text-xs text-muted-foreground">{receipt().acknowledgement === "unconfirmed" ? "原生 ACK 未确认" : "保留的终态回执"} · {receipt().action} · {receipt().outcome}</Text>
      <If when={receipt().acknowledgement === "retained"}><Button label="确认并清除原生回执" disabled={state().blocked()} onPress={() => { void acknowledge(receipt()); }} /></If>
    </View>}</Each>
    <If when={state().view} else={<Empty title={state().loading ? "正在读取远程状态…" : "远程状态不可用"} description="刷新会重新读取状态，不会重发操作。" />}>
      <If when={tab() === "account"}><AccountPanel state={state} /></If>
      <If when={tab() === "managed"}><ManagedPanel state={state} now={now} /></If>
      <If when={tab() === "ssh"}><SSHPanel state={state} /></If>
      <If when={tab() === "cloud"}><CloudPanel state={state} /></If>
    </If>
  </View>;
}

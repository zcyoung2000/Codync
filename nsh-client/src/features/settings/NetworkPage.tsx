import { cleanup, List, signal, Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { array, number, object, string, type FeatureClient } from "../contracts";
import { createMutation, createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";

export function NetworkPage(props: { client: FeatureClient }) {
  const listing = createRead(props.client, "networkView", () => ({}));
  const mutation = createMutation(props.client, listing.refresh);
  const mode = signal<"create" | "join" | null>(null);
  const networkName = signal("");
  const name = signal("");
  const connectorChoice = signal<"public" | "private" | "relay">("public");
  const relayAddress = signal("");
  const invite = signal("");
  const issued = signal<{ code: string; expiresAt: number } | null>(null);
  const inviteNetwork = signal<string | null>(null);
  const recovery = signal("");
  let inviteRequest = 0;
  cleanup(() => { inviteRequest++; });
  const closeInvite = () => {
    inviteRequest++;
    inviteNetwork.set(null);
    issued.set(null);
  };
  const makeInvite = async (networkId: string | null) => {
    if (!networkId || mutation.blocked()) return;
    const request = ++inviteRequest;
    inviteNetwork.set(networkId);
    issued.set(null);
    const result = await mutation.run("networkInvite", { network: networkId }, "生成网络邀请");
    if (request === inviteRequest && inviteNetwork() === networkId && result?.outcome === "succeeded") issued.set({ code: string(object(result.value).invite), expiresAt: number(object(result.value).expiresAt) });
  };
  const save = async () => {
    const kind = mode(); if (!kind || mutation.blocked() || (kind === "join" && !invite().trim())) return;
    const connector = connectorChoice() === "relay" ? relayAddress().trim() : connectorChoice();
    if (!connector) return;
    const result = await mutation.run(kind === "create" ? "networkCreate" : "networkJoin", {
      network: networkName().trim() || null, name: name().trim() || null, connector, ...(kind === "join" ? { invite: invite().trim() } : {}),
    }, kind === "create" ? "创建网络" : "加入网络");
    if (result?.outcome === "succeeded") {
      const code = string(object(result.value).recoveryCode);
      if (code) recovery.set(code);
      mode.set(null);
    }
  };
  const leave = async (id: string, title: string) => {
    const answer = await AlertDialog.show({ title: `离开“${title}”？`, description: "此电脑将不再通过这个网络连接其它成员。", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "leave", label: "离开", role: "destructive" }] });
    if (answer.action === "leave") await mutation.run("networkLeave", { network: id }, "离开网络");
  };
  return <View class="flex-1 min-w-0">
    <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-3 border-b border-border px-5"><Text role="header" class="flex-1 text-base font-semibold text-foreground">Network</Text><Button label="刷新网络" disabled={listing.loading()} onPress={() => void listing.refresh()} /><Button label="创建网络…" disabled={mutation.blocked()} onPress={() => mode.set("create")} /><Button label="使用邀请加入…" disabled={mutation.blocked()} onPress={() => mode.set("join")} /></View>
    <If when={listing.error() || mutation.error()}><Text role="alert" class="px-5 py-3 text-sm text-destructive">{listing.error() || mutation.error()}</Text></If>
    <List each={array(object(listing.value()).networks)} keyExtractor={item => string(object(item).id)} estimatedItemSize={190} class="flex-1" contentClass="gap-5 p-5"
      empty={<Empty title={listing.loading() ? "正在读取网络…" : props.client.online() ? "连接你的电脑" : "Host 未连接"} description="加入同一网络后，不同电脑上的 Bot 可以互相发送消息。" />}>
      {network => <Card title={string(object(network()).name)}>
        <Text class="text-sm text-muted-foreground">{string(object(network()).connector)}</Text>
        <Each of={array(object(network()).computers)}>{computer => <View class="flex-row items-center gap-3"><Text class="flex-1 text-sm text-foreground">{string(object(computer()).name)}{object(computer()).me === true ? "（此电脑）" : ""}</Text><Text class="text-sm text-muted-foreground">{object(computer()).online === true ? "在线" : "离线"} · {string(object(computer()).role)}</Text></View>}</Each>
        <View class="flex-row gap-2"><If when={object(network()).canInvite === true}><Button label="生成邀请" disabled={mutation.blocked()} onPress={() => void makeInvite(string(object(network()).id))} /></If><Button label="离开…" variant="ghost" disabled={mutation.blocked()} onPress={() => void leave(string(object(network()).id), string(object(network()).name))} /></View>
      </Card>}
    </List>
    <Dialog title={mode() === "join" ? "加入网络" : "创建网络"} open={mode() !== null} onOpenChange={open => { if (!open) mode.set(null); }} footer={<><Button label="取消" onPress={() => mode.set(null)} /><Button label="继续" variant="primary" disabled={mutation.blocked() || (connectorChoice() === "relay" && !relayAddress().trim()) || (mode() === "join" && !invite().trim())} onPress={() => void save()} /></>}>
      <Field label="网络名称" value={networkName()} onChange={networkName.set} onSubmit={() => void save()} placeholder="使用默认名称" /><Field label="此电脑的名称" value={name()} onChange={name.set} onSubmit={() => void save()} />
      <Select label="连接方式" value={connectorChoice()} items={[{ value: "public", title: "公共中继" }, { value: "private", title: "仅直接连接" }, { value: "relay", title: "使用自建中继" }]} onChange={value => { if (value === "public" || value === "private" || value === "relay") connectorChoice.set(value); }} />
      <If when={connectorChoice() === "relay"}><Field label="中继地址" value={relayAddress()} onChange={relayAddress.set} onSubmit={() => void save()} placeholder="https://" description="填写你运行的 iroh-relay 地址。" /></If>
      <If when={mode() === "join"}><Field label="邀请码" value={invite()} onChange={invite.set} onSubmit={() => void save()} /></If>
      <If when={mutation.error()}><Text role="alert" class="text-sm text-destructive">{mutation.error()}</Text></If>
    </Dialog>
    <Dialog title="网络邀请" open={inviteNetwork() !== null} onOpenChange={open => { if (!open) closeInvite(); }} footer={<><Button label="重新生成" disabled={mutation.blocked()} onPress={() => { const current = inviteNetwork(); if (current) void makeInvite(current); }} /><Button label="完成" onPress={closeInvite} /></>}>
      <If when={issued()}><Text style={{ userSelect: "text" }} class="text-sm text-foreground">{issued()?.code}</Text><Text class="text-sm text-muted-foreground">过期时间：{new Date(issued()?.expiresAt ?? 0).toLocaleString()}</Text></If>
      <If when={!issued() && !mutation.error()}><Text class="text-sm text-muted-foreground">正在生成邀请…</Text></If>
      <If when={mutation.error()}><Text role="alert" class="text-sm text-destructive">{mutation.error()}</Text></If>
    </Dialog>
    <Dialog title="保存网络恢复码" open={!!recovery()} onOpenChange={() => {}} footer={<Button label="我已保存恢复码" onPress={() => recovery.set("")} />}><Text class="text-sm text-muted-foreground">将它保存在安全位置，用于恢复网络。</Text><Text style={{ userSelect: "text" }} class="text-sm text-foreground">{recovery()}</Text></Dialog>
  </View>;
}

import { List, Scroll, signal, Text, View } from "nsh";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import type { Intent } from "./controller";
import type { PanelProps } from "./RemotePage";

export function AccountPanel(props: PanelProps) {
  const confirmation = signal<{ intent: Intent; title: string; message: string } | null>(null);
  const account = () => props.state().view!.account;
  const ask = (kind: "signOut" | "deleteAccount") => {
    const user = account().user;
    if (!user) return;
    const title = kind === "signOut" ? "退出此账户" : "删除账户";
    const intent = props.state().intent(kind, { userId: user.userId }, title);
    if (intent) confirmation.set({ intent, title, message: kind === "signOut"
      ? "此安装的账户设备身份将撤销。再次登录后，电脑仍需批准访问。"
      : "永久删除当前账户、电脑列表及所有通过账户授权的设备访问。电脑仍保留 Bot 和对话。这项操作无法撤销。" });
  };
  return <View class="flex-1 min-w-0">
    <Scroll class="max-h-80" contentClass="gap-5 p-5">
      <Card title="Codync 账户">
        <Text class="text-sm text-muted-foreground">登录后可以看到同一账户的电脑；每台电脑仍单独批准设备访问。</Text>
        <If when={!props.state().view!.capabilities.account || !account().configured}>
          <Text role="alert" class="text-sm text-destructive">账户服务未配置。需要在安装配置中提供此 NSH 应用自己的登录身份与回调 scheme。</Text>
        </If>
        <If when={!account().ready}><Text class="text-sm text-muted-foreground">正在恢复账户会话…</Text></If>
        <If when={account().error || props.state().view!.errors.account}><Text role="alert" class="text-sm text-destructive">{account().error || props.state().view!.errors.account}</Text></If>
        <If when={account().phase === "signedIn"}>
          <Text class="text-base font-semibold text-foreground">{account().user?.email || account().user?.userId}</Text>
          <View class="flex-row flex-wrap gap-2"><Button label="退出账户…" disabled={props.state().blocked()} onPress={() => ask("signOut")} /><Button label="删除账户…" variant="danger" disabled={props.state().blocked()} onPress={() => ask("deleteAccount")} /></View>
        </If>
        <If when={account().configured && account().ready && ["signedOut", "verificationRequired"].includes(account().phase)}>
          <If when={account().phase === "verificationRequired"}><Text role="alert" class="text-sm text-destructive">登录需要进一步验证，请重新选择登录方式完成验证。</Text></If>
          <View class="flex-row flex-wrap gap-2">
            <Each of={[{ id: "apple", title: "Apple" }, { id: "google", title: "Google" }, { id: "github", title: "GitHub" }] as const}>{provider => <Button label={`使用 ${provider().title} 登录`} disabled={props.state().blocked()} onPress={() => void props.state().submit(props.state().intent("beginSignIn", { provider: provider().id }, "开始登录"))} />}</Each>
          </View>
        </If>
        <If when={account().phase === "waitingForBrowser"}>
          <Text class="text-sm text-foreground">请在浏览器完成登录。取消后，旧回调不会完成本次登录。</Text>
          <Button label="取消登录" disabled={props.state().blocked() || !account().attempt} onPress={() => void props.state().submit(props.state().intent("cancelSignIn", { attempt: account().attempt! }, "取消登录"))} />
        </If>
      </Card>
    </Scroll>
    <Text role="header" class="px-5 py-3 text-sm font-semibold text-foreground">账户中的其他电脑</Text>
    <If when={props.state().view!.errors.computers}><Text role="alert" class="px-5 text-sm text-destructive">{props.state().view!.errors.computers}</Text></If>
    <List each={props.state().view!.computers.filter(item => !props.state().view!.managed.some(managed => managed.id === item.computerId))} keyExtractor={item => item.computerId} estimatedItemSize={100} class="flex-1" contentClass="gap-3 px-5 pb-5"
      empty={<Empty title={account().phase === "signedIn" ? "账户中没有其他电脑" : "登录后查看电脑"} />}>
      {computer => <Card title={computer().name}>
        <Text class="text-sm text-muted-foreground">{computer().cloud ? `${computer().cloud!.providerName} · ${computer().cloud!.region} · ${computer().cloud!.state === "stopped" || computer().cloud!.state === "stopping" ? "休眠中，发消息时唤醒" : computer().cloud!.state}` : computer().online ? "在线" : computer().olderCopy ? "较早的身份，已无法连接" : "离线"}</Text>
        <If when={!computer().online && !computer().cloud}>
          <Button label={`从账户移除 ${computer().name}…`} disabled={props.state().blocked()} onPress={() => {
            const intent = props.state().intent("removeAccountComputer", { computerId: computer().computerId, revision: computer().revision, userId: account().user!.userId }, "从账户移除电脑");
            if (intent) confirmation.set({ intent, title: `移除 ${computer().name}？`, message: "此电脑会离开账户，其账户设备将失去访问权。需要在该电脑上重新加入账户才能恢复；休眠电脑也可能显示离线。" });
          }} />
        </If>
      </Card>}
    </List>
    <Dialog title={confirmation()?.title ?? "确认操作"} open={confirmation() !== null} onOpenChange={open => { if (!open) confirmation.set(null); }} footer={<><Button label="取消" onPress={() => confirmation.set(null)} /><Button label="确认操作" variant="danger" disabled={props.state().blocked()} onPress={() => { const intent = confirmation()?.intent ?? null; confirmation.set(null); void props.state().submit(intent); }} /></>}>
      <Text class="text-sm text-foreground">{confirmation()?.message}</Text>
    </Dialog>
  </View>;
}

import { cleanup, List, Scroll, signal, Text, View } from "nsh";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import type { MutationMap } from "./contract";
import type { Intent } from "./controller";
import type { PanelProps } from "./RemotePage";

export function ManagedPanel(props: PanelProps & { now: () => number }) {
  const selected = signal<string | null>(null);
  const confirmation = signal<{ intent: Intent; title: string; message: string } | null>(null);
  const membership = signal<"join" | "leave" | "reach" | null>(null);
  const relay = signal("");
  const relayToken = signal("");
  const computer = () => props.state().view!.managed.find(item => item.id === selected()) ?? props.state().view!.managed[0];
  const target = () => ({ computerId: computer().id, revision: computer().revision });
  const blocked = () => props.state().blocked() || !computer()?.online || !computer()?.manageable;
  const ask = <Action extends keyof MutationMap>(action: Action, body: MutationMap[Action], title: string, message: string) => {
    const intent = props.state().intent(action, body, title);
    if (intent) confirmation.set({ intent, title, message });
  };
  const preview = async (mode: "join" | "leave" | "reach") => {
    membership.set(mode);
    await props.state().readDetail(mode === "leave" ? "leavePreview" : "joinPreview", target());
  };
  const closeMembership = () => { membership.set(null); props.state().closeDetail(); };
  const join = () => {
    const inspected = props.state().preview;
    const user = props.state().view!.account.user;
    if (!inspected || inspected.expiresAt <= props.now()) return;
    if (membership() !== "leave" && !user) return;
    const intent = membership() === "leave"
      ? props.state().intent("leaveAccount", { ...target(), previewToken: inspected.token }, "移出账户")
      : props.state().intent("joinAccount", { ...target(), previewToken: inspected.token, userId: user!.userId }, "加入账户");
    closeMembership();
    void props.state().submit(intent);
  };
  const hideOffer = () => {
    const offer = props.state().offer;
    props.state().hideOffer();
    if (offer) void props.state().submit(props.state().intent("clearPairingOffer", { computerId: offer.computerId }, "清除本机配对显示"));
  };
  cleanup(() => { relayToken.set(""); props.state().hideOffer(); });
  return <Scroll class="flex-1 min-w-0" contentClass="gap-5 p-5">
    <If when={props.state().view!.errors.managed}><Text role="alert" class="text-sm text-destructive">{props.state().view!.errors.managed}</Text></If>
    <If when={props.state().view!.managed.length > 0} else={<Empty title="没有可管理的电脑" description="连接本机 Host 或添加 SSH 电脑后，可在这里管理远程访问。" />}>
      <Select label="管理的电脑" value={computer()?.id ?? null} items={props.state().view!.managed.map(item => ({ value: item.id, title: `${item.name} · ${item.transport === "ssh" ? "SSH" : "本机"}` }))} onChange={value => { selected.set(value); relay.set(""); relayToken.set(""); membership.set(null); confirmation.set(null); props.state().closeDetail(); hideOffer(); }} />
      <Card title={computer()?.name}>
        <Text class="text-sm text-foreground">{computer()?.online ? computer()?.manageable ? "已连接，可管理" : "Host 版本或权限不支持管理" : "电脑未连接"}</Text>
        <If when={computer()?.cloud}>
          <Switch label="从任何地方访问" checked={computer().cloud!.enabled} disabled={blocked()} onChange={enabled => {
            if (enabled && computer().cloud!.joinsAccountOnEnable && props.state().view!.account.user) void preview("reach");
            else void props.state().submit(props.state().intent("setCloud", { ...target(), enabled, accountChoice: "none" }, "更新远程访问"));
          }} />
          <Text class="text-sm text-muted-foreground">{computer().cloud!.lastError || (computer().cloud!.connected ? "加密中继已连接" : computer().cloud!.enabled ? "正在等待中继连接" : "中继已关闭，手机只能通过同一网络访问")}</Text>
          <If when={computer().cloud!.enabled}>
            <Text class="text-sm text-muted-foreground">当前中继：{computer().cloud!.url || "默认 Codync 中继"}</Text>
            <Field label="新的中继地址" value={relay()} onChange={relay.set} placeholder="https://，留空恢复默认" disabled={blocked()} />
            <Button label="保存中继地址" disabled={blocked()} onPress={() => { const url = relay().trim(); relay.set(""); void props.state().submit(props.state().intent("setRelay", { ...target(), url: url || null }, "更新中继地址")); }} />
            <If when={computer().cloud!.relay === "private"}>
              <Field label="私有中继注册令牌" value={relayToken()} onChange={relayToken.set} masked disabled={blocked()} placeholder={computer().cloud!.tokenSet ? "已有令牌，输入新值替换" : "输入中继提供的令牌"} />
              <Button label="替换中继令牌" disabled={blocked() || !relayToken().trim()} onPress={() => { const token = relayToken().trim(); relayToken.set(""); void props.state().submit(props.state().intent("setRelay", { ...target(), url: computer().cloud!.url, token }, "替换中继令牌")); }} />
            </If>
          </If>
          <If when={computer().cloud!.relay !== "private"}>
            <Text class="text-sm text-foreground">{computer().cloud!.owner ? `所属账户：${computer().cloud!.owner!.email || computer().cloud!.owner!.userId}` : "未加入账户"}</Text>
            <If when={computer().cloud!.owner} else={<If when={props.state().view!.account.user && computer().cloud!.canJoinAccount}><Button label="加入当前账户…" disabled={blocked()} onPress={() => void preview("join")} /></If>}>
              <Button label="从账户移除此电脑…" disabled={blocked()} onPress={() => void preview("leave")} />
              <Switch label="跳过六位代码检查" checked={computer().cloud!.approval === "auto"} disabled={blocked()} onChange={enabled => {
                if (enabled) ask("setApproval", { ...target(), approval: "auto" }, "允许账户设备免代码进入", "此账户的设备将无需本机确认即可完全控制此电脑的文件、终端和 Bot。若账户或云服务被入侵，将失去代码检查的保护。");
                else void props.state().submit(props.state().intent("setApproval", { ...target(), approval: "code" }, "恢复代码检查"));
              }} />
              <If when={computer().cloud!.assistants !== null}><Switch label="允许 Cloud assistants" checked={computer().cloud!.assistants === true} disabled={blocked()} onChange={enabled => ask("setAssistants", { ...target(), enabled }, enabled ? "允许 Cloud assistants" : "关闭 Cloud assistants", enabled ? "你账户中的 ChatGPT 或 Claude 可以向此电脑的 Bot 发消息；Codync 云服务可以读取这些调用。" : "Cloud assistants 将不能再向此电脑的 Bot 发消息。")}/></If>
            </If>
          </If>
        </If>
        <Button label="生成手机配对码" disabled={blocked()} onPress={() => { props.state().hideOffer(); void props.state().submit(props.state().intent("pairingOffer", { ...target(), shortCode: true }, "生成配对码")); }} />
        <If when={props.state().offer?.computerId === computer()?.id && (props.state().offer?.expiresAt ?? 0) > props.now()}>
          <Text class="text-base font-semibold text-foreground" style={{ userSelect: "text" }}>{props.state().offer?.shortCode || "使用下方一次性配对链接"}</Text>
          <Text class="text-sm text-foreground" style={{ userSelect: "text" }}>{props.state().offer?.pairingUrl}</Text>
          <Text class="text-sm text-muted-foreground">仅可使用一次，失效时间：{new Date(props.state().offer?.expiresAt ?? 0).toLocaleTimeString()}。请在手机 Codync 中使用配对码或配对链接。</Text>
          <Button label="隐藏配对码" onPress={hideOffer} />
        </If>
      </Card>
      <Card title="账户访问请求">
        <List each={computer()?.accessRequests ?? []} keyExtractor={item => item.id} estimatedItemSize={160} class="h-60" contentClass="gap-4" empty={<Text class="text-sm text-muted-foreground">没有等待审批的账户设备。</Text>}>
          {request => <View class="gap-2 border-b border-border pb-3">
            <Text class="text-sm font-semibold text-foreground">{request().deviceName} · {request().platform}</Text><Text class="text-sm text-muted-foreground">{request().email}</Text>
            <Text style={{ userSelect: "text" }} class="text-base font-semibold text-foreground">{request().code || "等待设备显示代码…"}</Text>
            <Text class="text-sm text-muted-foreground">只批准在另一设备上显示完全相同代码的请求。</Text>
            <View class="flex-row gap-2"><Button label={`拒绝 ${request().deviceName}`} disabled={blocked() || request().expiresAt <= props.now()} onPress={() => void props.state().submit(props.state().intent("decideAccess", { ...target(), requestId: request().id, requestRevision: request().revision, approve: false }, "拒绝访问"))} /><Button label={`批准 ${request().deviceName}`} disabled={blocked() || !request().code || request().expiresAt <= props.now()} onPress={() => ask("decideAccess", { ...target(), requestId: request().id, requestRevision: request().revision, approve: true }, "批准访问", `确认 ${request().deviceName} 上的代码也是 ${request().code}。此设备将获得此电脑的访问权。`)} /></View>
          </View>}
        </List>
      </Card>
      <Card title="手机配对请求">
        <List each={computer()?.pairingRequests ?? []} keyExtractor={item => item.id} estimatedItemSize={190} class="h-60" contentClass="gap-4" empty={<Text class="text-sm text-muted-foreground">没有等待确认的手机。</Text>}>
          {request => <View class="gap-2 border-b border-border pb-3">
            <Text class="text-sm font-semibold text-foreground">{request().deviceName} · {request().email || request().platform}</Text><Text style={{ userSelect: "text" }} class="text-base font-semibold text-foreground">{request().code}</Text>
            <Text class="text-sm text-muted-foreground">{request().removes.length ? `加入该手机的账户将移除：${request().removes.join("、")}` : "请比较手机上的代码，再选择授权范围。"}</Text>
            <View class="flex-row flex-wrap gap-2">
              <Button label={`拒绝配对 ${request().deviceName}`} disabled={blocked() || request().expiresAt <= props.now()} onPress={() => void props.state().submit(props.state().intent("decidePairing", { ...target(), requestId: request().id, requestRevision: request().revision, decision: "decline" }, "拒绝配对"))} />
              <If when={!request().canJoin}><Button label="允许此手机" disabled={blocked() || !request().code || request().expiresAt <= props.now()} onPress={() => ask("decidePairing", { ...target(), requestId: request().id, requestRevision: request().revision, decision: "approve" }, "配对此手机", `确认手机代码为 ${request().code}，批准此手机访问。`)} /></If>
              <If when={request().canJoin && request().phoneOnly}><Button label="仅配对此手机" disabled={blocked() || !request().code || request().expiresAt <= props.now()} onPress={() => ask("decidePairing", { ...target(), requestId: request().id, requestRevision: request().revision, decision: "phoneOnly" }, "配对此手机", `确认手机代码为 ${request().code}，仅批准此手机访问。`)} /></If>
              <If when={request().canJoin}><Button label="配对并加入手机账户…" disabled={blocked() || !request().code || request().expiresAt <= props.now()} onPress={() => ask("decidePairing", { ...target(), requestId: request().id, requestRevision: request().revision, decision: "joinAccount" }, "配对并加入账户", `确认手机代码为 ${request().code}。加入 ${request().email || "该手机的账户"}，移除设备：${request().removes.join("、") || "无"}。`)} /></If>
            </View>
          </View>}
        </List>
      </Card>
      <Card title="已授权设备">
        <List each={computer()?.devices ?? []} keyExtractor={item => item.key} estimatedItemSize={100} class="h-60" contentClass="gap-3" empty={<Text class="text-sm text-muted-foreground">尚无已授权设备。</Text>}>
          {device => <View class="gap-2 border-b border-border pb-3"><Text class="text-sm font-semibold text-foreground">{device().name}</Text><Text class="text-sm text-muted-foreground">{device().source === "account" ? "通过账户批准" : "通过配对链接授权"} · {device().connected ? "已连接" : device().lastSeenAt ? new Date(device().lastSeenAt!).toLocaleString() : "未连接"}</Text><Button label={`撤销 ${device().name}…`} disabled={blocked()} onPress={() => ask("revokeDevice", { ...target(), key: device().key }, "撤销设备访问", `${device().name} 将立即断开，需要重新配对或申请访问。`)} /></View>}
        </List>
      </Card>
    </If>
    <Dialog title={membership() === "leave" ? "移出账户" : "加入当前账户"} open={membership() !== null} onOpenChange={open => { if (!open) closeMembership(); }} footer={<><Button label="取消" onPress={closeMembership} /><If when={membership() === "reach"}><Button label="使用自己的中继" disabled={blocked()} onPress={() => { const intent = props.state().intent("setCloud", { ...target(), enabled: true, accountChoice: "ownRelay" }, "开启远程访问"); closeMembership(); void props.state().submit(intent); }} /></If><Button label={membership() === "leave" ? "确认移出账户" : "确认加入账户"} variant="danger" disabled={blocked() || props.state().detailLoading || !props.state().preview || (props.state().preview?.expiresAt ?? 0) <= props.now()} onPress={join} /></>}>
      <Text class="text-sm text-foreground">{membership() === "leave" ? "离开账户将撤销此电脑已授权设备的访问，二维码配对的设备也包括在内。" : "加入账户也会开启远程访问，并撤销不再符合此账户的设备授权。"}</Text>
      <Text class="text-sm text-foreground">{props.state().detailLoading ? "正在读取受影响设备…" : props.state().preview?.namesKnown ? `受影响设备：${props.state().preview?.names.join("、") || "无"}` : "此 Host 无法列出名称；仍会移除受影响设备。"}</Text>
      <If when={props.state().detailError}><Text role="alert" class="text-sm text-destructive">{props.state().detailError}</Text></If>
    </Dialog>
    <Dialog title={confirmation()?.title ?? "确认授权"} open={confirmation() !== null} onOpenChange={open => { if (!open) confirmation.set(null); }} footer={<><Button label="取消" onPress={() => confirmation.set(null)} /><Button label="确认授权操作" variant="danger" disabled={blocked()} onPress={() => { const intent = confirmation()?.intent ?? null; confirmation.set(null); void props.state().submit(intent); }} /></>}><Text class="text-sm text-foreground">{confirmation()?.message}</Text></Dialog>
  </Scroll>;
}

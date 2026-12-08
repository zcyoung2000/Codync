import { cleanup, List, openUrl, Scroll, signal, Text, View } from "nsh";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import type { CloudMachine } from "./contract";
import type { Intent } from "./controller";
import { canCreate, canDeleteSnapshots, machineStatus, safeWebUrl } from "./model";
import type { PanelProps } from "./RemotePage";

export function CloudPanel(props: PanelProps) {
  const providerId = signal<string | null>(null);
  const keyFor = signal<string | null>(null);
  const key = signal("");
  const name = signal("");
  const rename = signal<CloudMachine | null>(null);
  const renameText = signal("");
  const creating = signal(false);
  const confirmation = signal<{ intent: Intent; message: string } | null>(null);
  const webError = signal("");
  const view = () => props.state().view!;
  const provider = () => view().cloud.providers.find(item => item.provider === providerId());
  const keyProvider = () => view().cloud.providers.find(item => item.provider === keyFor());
  const closeKey = () => { key.set(""); keyFor.set(null); };
  cleanup(() => key.set(""));
  const openWeb = (url: string) => {
    webError.set("");
    if (!safeWebUrl(url)) { webError.set("此提供商链接不是有效 HTTPS 地址。"); return; }
    void openUrl(url).then(result => { if (!result.opened) webError.set("系统未能打开提供商页面。"); }).catch(() => webError.set("无法打开提供商页面。"));
  };
  const saveKey = async () => {
    const provider = keyFor(); const secret = key().trim();
    key.set("");
    if (!provider || !secret) return;
    const result = await props.state().submit(props.state().intent("cloudSaveKey", { provider, key: secret }, "保存提供商密钥"));
    if (result?.outcome === "succeeded") closeKey();
  };
  return <View class="flex-1 min-w-0">
    <View class="gap-3 p-5">
      <Text class="text-sm text-muted-foreground">云电脑运行在你自己的提供商账户上，唤醒期间由提供商计费。空闲后休眠，发消息时自动唤醒。</Text>
      <If when={view().account.phase !== "signedIn"}><Text class="text-sm text-foreground">请先登录账户，再管理云电脑。</Text></If>
      <If when={!view().capabilities.cloud}><Text role="alert" class="text-sm text-destructive">此原生会话尚未提供云电脑管理能力。</Text></If>
      <If when={view().cloud.error || webError()}><Text role="alert" class="text-sm text-destructive">{view().cloud.error || webError()}</Text></If>
      <If when={view().account.phase === "signedIn" && view().capabilities.cloud && view().cloud.loaded}>
        <Text class="text-sm text-foreground">{view().cloud.available ? `${view().cloud.machines.length} / ${view().cloud.limit} 台云电脑` : "此账户当前不能创建云电脑，仍可管理已有电脑和密钥。"}</Text>
        <View class="flex-row gap-2"><If when={view().cloud.available}><Button label="新建云电脑…" disabled={props.state().blocked()} onPress={() => { creating.set(true); name.set(""); providerId.set(view().cloud.providers[0]?.provider ?? null); }} /></If><Button label="管理提供商密钥…" disabled={props.state().blocked() || !view().cloud.providers.length} onPress={() => { key.set(""); keyFor.set(view().cloud.providers[0]?.provider ?? null); }} /></View>
      </If>
    </View>
    <List each={view().cloud.machines} keyExtractor={item => item.cloudComputerId} estimatedItemSize={175} class="flex-1" contentClass="gap-4 px-5 pb-5" empty={<Empty title={view().cloud.loaded ? "尚无云电脑" : "云电脑状态尚未读取"} description="刷新状态以获取账户允许的提供商与额度。" />}>
      {machine => <Card title={machine().name}>
        <Text class="text-sm text-muted-foreground">{machine().providerName} · {machine().region}</Text>
        <Text class="text-sm text-foreground">{machineStatus(machine(), view().cloud.providers.find(item => item.provider === machine().provider))}</Text>
        <If when={machine().backupAt}><Text class="text-sm text-muted-foreground">备份时间：{new Date(machine().backupAt!).toLocaleString()}</Text></If>
        <View class="flex-row flex-wrap gap-2">
          <Button label={`重命名 ${machine().name}…`} disabled={props.state().blocked()} onPress={() => { rename.set(machine()); renameText.set(machine().name); }} />
          <Button label={`${machine().providerName} API key…`} disabled={props.state().blocked()} onPress={() => { key.set(""); keyFor.set(machine().provider); }} />
          <If when={machine().snapshots !== false}><Button label={`删除 ${machine().name} 的快照…`} disabled={props.state().blocked() || !canDeleteSnapshots(machine())} onPress={() => { const intent = props.state().intent("cloudDeleteSnapshots", { cloudComputerId: machine().cloudComputerId, revision: machine().revision }, "删除云电脑快照"); if (intent) confirmation.set({ intent, message: "永久删除此前保存的状态及备份。电脑和当前文件保留；电脑休眠时服务可能拒绝此操作。" }); }} /></If>
          <Button label={`删除云电脑 ${machine().name}…`} variant="danger" disabled={props.state().blocked()} onPress={() => { const intent = props.state().intent("cloudDelete", { cloudComputerId: machine().cloudComputerId, revision: machine().revision }, "删除云电脑"); if (intent) confirmation.set({ intent, message: `将永久删除 ${machine().name} 上的 Bot、对话、文件和登录状态，以及快照与备份。无法撤销。` }); }} />
        </View>
      </Card>}
    </List>
    <Dialog title="新建云电脑" open={creating() && keyFor() === null} onOpenChange={creating.set} footer={<><Button label="取消" onPress={() => creating.set(false)} /><Button label="创建云电脑" variant="primary" disabled={props.state().blocked() || !canCreate(view(), provider()) || !name().trim()} onPress={() => {
      const chosen = provider(); if (!chosen) return;
      void props.state().submit(props.state().intent("cloudCreate", { provider: chosen.provider, name: name().trim().slice(0, 64) }, "创建云电脑")).then(result => { if (result?.outcome === "succeeded") creating.set(false); });
    }} /></>}>
      <Select label="云提供商" value={providerId()} items={view().cloud.providers.map(item => ({ value: item.provider, title: `${item.name} · ${item.region}` }))} onChange={providerId.set} disabled={props.state().blocked()} />
      <If when={provider()}>
        <Text class="text-sm text-foreground">{provider()?.plan || "费用由提供商收取。"}</Text>
        <Text class="text-sm text-muted-foreground">{provider()?.credential?.problem || provider()?.credential?.hint || "请先添加该提供商的 API key。"}</Text>
        <Button label="设置此提供商的 API key…" disabled={props.state().blocked()} onPress={() => { key.set(""); keyFor.set(providerId()); }} />
      </If>
      <Field label="云电脑名称" value={name()} onChange={value => name.set(value.slice(0, 64))} disabled={props.state().blocked()} />
      <If when={view().cloud.machines.length >= view().cloud.limit}><Text role="alert" class="text-sm text-destructive">已达到 {view().cloud.limit} 台额度，请先删除一台再创建。</Text></If>
    </Dialog>
    <Dialog title="提供商 API key" open={keyFor() !== null && confirmation() === null} onOpenChange={open => { if (!open) closeKey(); }} footer={<><Button label="关闭" onPress={closeKey} /><Button label="保存 API key" variant="primary" disabled={props.state().blocked() || !key().trim() || !keyProvider()} onPress={() => void saveKey()} /></>}>
      <Scroll class="max-h-96" contentClass="gap-3">
        <Select label="管理密钥的提供商" value={keyFor()} items={view().cloud.providers.map(item => ({ value: item.provider, title: item.name }))} onChange={value => { key.set(""); keyFor.set(value); }} disabled={props.state().blocked()} />
        <If when={keyProvider()}>
          <Text class="text-sm text-foreground">{keyProvider()?.credential?.hint || "尚未保存密钥"}</Text>
          <If when={keyProvider()?.credential?.problem}><Text role="alert" class="text-sm text-destructive">{keyProvider()?.credential?.problem}</Text></If>
          <Text class="text-sm text-muted-foreground">提供商会验证密钥，云服务加密保存它，以便唤醒和休眠电脑。这里不会显示已保存的密钥。</Text>
          <Text class="text-sm text-muted-foreground">{keyProvider()?.setup.steps?.join("\n")}</Text>
          <If when={keyProvider()?.setup.commands}><Text style={{ userSelect: "text" }} class="text-sm text-foreground">{keyProvider()?.setup.commands}</Text></If>
          <If when={keyProvider()?.setup.page}><Button label="打开提供商密钥设置" onPress={() => openWeb(keyProvider()!.setup.page)} /></If>
          <If when={keyProvider()?.offer}><Text class="text-sm text-muted-foreground">{keyProvider()?.offer?.detail}</Text><Button label={keyProvider()?.offer?.label || "查看提供商方案"} onPress={() => openWeb(keyProvider()!.offer!.url)} /></If>
          <Field label="新的 API key" value={key()} onChange={key.set} masked placeholder={keyProvider()?.keyPrompt} disabled={props.state().blocked()} />
          <If when={keyProvider()?.credential}>
            <Button label="删除此提供商的密钥…" disabled={props.state().blocked() || view().cloud.machines.some(item => item.provider === keyFor())} onPress={() => { const intent = props.state().intent("cloudRemoveKey", { provider: keyFor()! }, "删除提供商密钥"); if (intent) confirmation.set({ intent, message: "从 Codync 云端删除保存的密钥。不会在提供商账户撤销此 key；该提供商上仍有云电脑时不可删除。" }); }} />
            <If when={view().cloud.machines.some(item => item.provider === keyFor())}><Text class="text-sm text-muted-foreground">此提供商仍有云电脑，云服务需要该密钥管理它们，暂时不能删除。</Text></If>
          </If>
          <If when={webError()}><Text role="alert" class="text-sm text-destructive">{webError()}</Text></If>
        </If>
      </Scroll>
    </Dialog>
    <Dialog title="重命名云电脑" open={rename() !== null} onOpenChange={open => { if (!open) rename.set(null); }} footer={<><Button label="取消" onPress={() => rename.set(null)} /><Button label="保存名称" variant="primary" disabled={props.state().blocked() || !renameText().trim()} onPress={() => { const machine = rename(); if (!machine) return; void props.state().submit(props.state().intent("cloudRename", { cloudComputerId: machine.cloudComputerId, revision: machine.revision, name: renameText().trim().slice(0, 64) }, "重命名云电脑")).then(result => { if (result?.outcome === "succeeded") rename.set(null); }); }} /></>}><Field label="新的云电脑名称" value={renameText()} onChange={value => renameText.set(value.slice(0, 64))} /></Dialog>
    <Dialog title={confirmation()?.intent.label ?? "确认云电脑操作"} open={confirmation() !== null} onOpenChange={open => { if (!open) confirmation.set(null); }} footer={<><Button label="取消" onPress={() => confirmation.set(null)} /><Button label="确认云电脑操作" variant="danger" disabled={props.state().blocked()} onPress={() => { const intent = confirmation()?.intent ?? null; confirmation.set(null); void props.state().submit(intent); }} /></>}><Text class="text-sm text-foreground">{confirmation()?.message}</Text></Dialog>
  </View>;
}

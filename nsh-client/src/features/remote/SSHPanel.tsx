import { List, signal, Text, View } from "nsh";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import type { SSHProfile } from "./contract";
import type { Intent } from "./controller";
import { profileInput, sshDraft, type SSHDraft } from "./model";
import type { PanelProps } from "./RemotePage";

export function SSHPanel(props: PanelProps) {
  const editing = signal<{ profile: SSHProfile | null; draft: SSHDraft } | null>(null);
  const problem = signal("");
  const confirmation = signal<{ intent: Intent; message: string } | null>(null);
  const view = () => props.state().view!;
  const edit = (profile: SSHProfile | null, host = "") => {
    const draft = sshDraft(profile, view().ssh.defaultRemotePort);
    if (host) draft.host = host;
    editing.set({ profile, draft }); problem.set("");
  };
  const change = (field: keyof SSHDraft, value: string) => editing.update(current => current ? { ...current, draft: { ...current.draft, [field]: value } } : null);
  const save = async () => {
    const current = editing(); if (!current) return;
    const checked = profileInput(current.draft); problem.set(checked.error);
    if (!checked.profile) return;
    const existing = current.profile ? { profileId: current.profile.id, revision: current.profile.revision } : null;
    const result = await props.state().submit(props.state().intent("sshSave", { profile: checked.profile, existing }, "保存 SSH 电脑"));
    if (result?.outcome === "succeeded") editing.set(null);
    else if (result) problem.set(result.outcome === "unknown" ? "保存结果未知，请先核对回执。" : "未能保存，请核对配置路径与当前权限。");
  };
  return <View class="flex-1 min-w-0">
    <View class="gap-3 p-5">
      <Text class="text-sm text-muted-foreground">通过 SSH 隧道访问另一台电脑的 codync-host。使用本机 SSH 配置与 ssh-agent，关闭 agent forwarding；不接受密码或私钥内容。</Text>
      <If when={!view().capabilities.ssh}><Text role="alert" class="text-sm text-destructive">此原生会话尚未提供 SSH 管理能力。</Text></If>
      <If when={view().errors.ssh}><Text role="alert" class="text-sm text-destructive">{view().errors.ssh}</Text></If>
      <View class="flex-row flex-wrap gap-2"><Button label="添加 SSH 电脑…" disabled={props.state().blocked() || !view().capabilities.ssh} onPress={() => edit(null)} /><Button label="查看 SSH 配置中的电脑" disabled={props.state().blocked() || !view().capabilities.ssh || props.state().detailLoading} onPress={() => void props.state().readDetail("sshConfig", {})} /></View>
      <If when={props.state().config?.access === "ask" || props.state().config?.access === "denied"}>
        <Text class="text-sm text-foreground">允许读取本机 ~/.ssh/config 中的主机别名？不会上传或连接这些主机。</Text>
        <View class="flex-row gap-2"><Button label="允许读取 SSH 配置" disabled={props.state().blocked()} onPress={() => void props.state().submit(props.state().intent("sshConfigAccess", { access: "allowed" }, "允许读取 SSH 配置")).then(result => { if (result?.outcome === "succeeded") void props.state().readDetail("sshConfig", {}); })} /><Button label="暂不读取" disabled={props.state().blocked()} onPress={() => void props.state().submit(props.state().intent("sshConfigAccess", { access: "denied" }, "拒绝读取 SSH 配置")).then(result => { if (result?.outcome === "succeeded") void props.state().readDetail("sshConfig", {}); })} /></View>
      </If>
      <If when={props.state().detailError}><Text role="alert" class="text-sm text-destructive">{props.state().detailError}</Text></If>
      <If when={props.state().config?.access === "allowed"}>
        <List each={props.state().config?.hosts.filter(host => !view().ssh.profiles.some(profile => profile.host === host.alias)) ?? []} keyExtractor={item => item.alias} estimatedItemSize={70} class="h-36" contentClass="gap-2" empty={<Text class="text-sm text-muted-foreground">没有尚未添加的 SSH 别名。</Text>}>
          {host => <View class="flex-row items-center gap-3"><Text class="flex-1 text-sm text-foreground">{host().alias} · {host().user ? `${host().user}@` : ""}{host().hostname || "SSH config"}</Text><Button label={`添加 ${host().alias}`} disabled={props.state().blocked()} onPress={() => edit(null, host().alias)} /></View>}
        </List>
      </If>
    </View>
    <List each={view().ssh.profiles} keyExtractor={item => item.id} estimatedItemSize={235} class="flex-1" contentClass="gap-4 px-5 pb-5" empty={<Empty title="尚未添加 SSH 电脑" description="先让 Terminal 中的 ssh 无需密码提示即可连接，再添加电脑。" />}>
      {profile => <Card title={profile().name || profile().host}>
        <Text class="text-sm text-muted-foreground">{profile().user ? `${profile().user}@` : ""}{profile().host}{profile().port ? `:${profile().port}` : ""} · Codync {profile().remotePort}</Text>
        <Text role={view().ssh.status[profile().id]?.kind === "failed" ? "alert" : undefined} class="text-sm text-foreground">{view().ssh.status[profile().id]?.message || view().ssh.status[profile().id]?.step || ({ idle: "未连接", connecting: "正在连接", confirmHostKey: "等待确认主机密钥", connected: "隧道已连接", retrying: "正在等待重连", failed: "连接失败", notInstalled: "远端未安装 codync-host", installing: "正在安装 codync-host" }[view().ssh.status[profile().id]?.kind ?? "idle"])}</Text>
        <If when={view().ssh.status[profile().id]?.detail}><Text style={{ userSelect: "text" }} class="text-sm text-muted-foreground">{view().ssh.status[profile().id]?.detail}</Text></If>
        <View class="flex-row flex-wrap gap-2">
          <If when={["connecting", "connected", "retrying", "installing", "confirmHostKey"].includes(view().ssh.status[profile().id]?.kind ?? "idle")} else={<Button label={`连接 ${profile().name || profile().host}`} disabled={props.state().blocked()} onPress={() => void props.state().submit(props.state().intent("sshConnect", { profileId: profile().id, revision: profile().revision }, "连接 SSH"))} />}>
            <Button label={`断开 ${profile().name || profile().host}`} disabled={props.state().blocked()} onPress={() => void props.state().submit(props.state().intent("sshDisconnect", { profileId: profile().id, revision: profile().revision }, "断开 SSH"))} />
          </If>
          <Button label={`编辑 ${profile().name || profile().host}…`} disabled={props.state().blocked()} onPress={() => edit(profile())} />
          <Button label={`移除 ${profile().name || profile().host}…`} disabled={props.state().blocked()} onPress={() => { const intent = props.state().intent("sshRemove", { profileId: profile().id, revision: profile().revision }, "移除 SSH 电脑"); if (intent) confirmation.set({ intent, message: "移除此本机 SSH 配置并断开隧道；不会删除远端文件、Bot 或 Host。" }); }} />
        </View>
        <If when={view().ssh.status[profile().id]?.kind === "confirmHostKey"}>
          <Text class="text-sm text-foreground">首次连接，请与电脑所有者核对以下主机密钥指纹：</Text>
          <Text style={{ userSelect: "text" }} class="text-sm text-foreground">{view().ssh.status[profile().id]?.fingerprints?.join("\n")}</Text>
          <Text style={{ userSelect: "text" }} class="text-sm text-muted-foreground">ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub</Text>
          <Button label={`信任 ${profile().host} 并连接…`} disabled={props.state().blocked() || !view().ssh.status[profile().id]?.challenge || !view().ssh.status[profile().id]?.fingerprints?.length} onPress={() => {
            const status = view().ssh.status[profile().id];
            const intent = props.state().intent("sshTrustHostKey", { profileId: profile().id, revision: profile().revision, challenge: status.challenge!, fingerprints: status.fingerprints! }, "信任主机密钥");
            if (intent) confirmation.set({ intent, message: `仅当所有者看到的指纹与此处完全相同才继续：\n${status.fingerprints!.join("\n")}` });
          }} />
        </If>
        <If when={view().ssh.status[profile().id]?.kind === "notInstalled"}>
          <If when={view().ssh.status[profile().id]?.installFailure}><Text style={{ userSelect: "text" }} class="text-sm text-destructive">{view().ssh.status[profile().id]?.installFailure}</Text></If>
          <If when={view().capabilities.sshInstall && !["cmd", "powershell"].includes(view().ssh.status[profile().id]?.shell ?? "posix")} else={<Text class="text-sm text-muted-foreground">请在此电脑安装相应 Codync 应用并打开一次；此平台或开发发行版不能通过 SSH 自动安装 Host。</Text>}>
            <Button label={`在 ${profile().host} 安装 Host…`} disabled={props.state().blocked()} onPress={() => { const intent = props.state().intent("sshInstall", { profileId: profile().id, revision: profile().revision }, "安装远端 Host"); if (intent) confirmation.set({ intent, message: "将在远端运行官方安装器和 codync-host install，然后连接。安装会写入远端文件并设置 Host 服务。" }); }} />
          </If>
        </If>
        <If when={view().ssh.needsLinger.includes(profile().id)}><Text class="text-sm text-muted-foreground">需要在远端手动运行以下命令，才能在退出登录后保持 Host 运行：</Text><Text style={{ userSelect: "text" }} class="text-sm text-foreground">{'sudo loginctl enable-linger "$USER"'}</Text></If>
      </Card>}
    </List>
    <Dialog title={editing()?.profile ? "编辑 SSH 电脑" : "添加 SSH 电脑"} open={editing() !== null} onOpenChange={open => { if (!open) editing.set(null); }} footer={<><Button label="取消" onPress={() => editing.set(null)} /><Button label="保存并连接 SSH" variant="primary" disabled={props.state().blocked()} onPress={() => void save()} /></>}>
      <Field label="电脑名称" value={editing()?.draft.name ?? ""} onChange={value => change("name", value)} />
      <Field label="SSH 主机" value={editing()?.draft.host ?? ""} onChange={value => change("host", value)} placeholder="SSH 别名或主机名" testID="remote-ssh-host" />
      <Field label="SSH 用户" value={editing()?.draft.user ?? ""} onChange={value => change("user", value)} placeholder="使用 SSH config" />
      <Field label="SSH 端口" value={editing()?.draft.port ?? ""} onChange={value => change("port", value)} placeholder="使用 SSH config" />
      <Field label="密钥文件绝对路径" value={editing()?.draft.identityFile ?? ""} onChange={value => change("identityFile", value)} placeholder="留空使用 ssh-agent / SSH config" description="只传路径，由本机校验文件；不读取或上传私钥内容。" />
      <Field label="Codync 端口" value={editing()?.draft.remotePort ?? ""} onChange={value => change("remotePort", value)} />
      <Text class="text-sm text-muted-foreground">保存后会连接。编辑已有电脑时，先断开旧隧道再使用新配置连接。</Text>
      <If when={problem()}><Text role="alert" class="text-sm text-destructive">{problem()}</Text></If>
    </Dialog>
    <Dialog title={confirmation()?.intent.label ?? "确认 SSH 操作"} open={confirmation() !== null} onOpenChange={open => { if (!open) confirmation.set(null); }} footer={<><Button label="取消" onPress={() => confirmation.set(null)} /><Button label="确认 SSH 操作" variant="danger" disabled={props.state().blocked()} onPress={() => { const intent = confirmation()?.intent ?? null; confirmation.set(null); void props.state().submit(intent); }} /></>}><Text class="text-sm text-foreground">{confirmation()?.message}</Text></Dialog>
  </View>;
}

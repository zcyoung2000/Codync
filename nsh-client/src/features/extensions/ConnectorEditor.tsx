import { cleanup, computed, effect, Scroll, signal, Text, untracked, View } from "nsh";
import type { FeatureClient } from "../contracts";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Tabs } from "../../ui/Tabs";
import { ConnectorInstaller, customConnectorRequest, importConnectorRequest, type ConnectorAttempt, type ConnectorMode, type ConnectorRequest } from "./connectors";

export function ConnectorEditor(props: { client: FeatureClient; kind: "connector" | "import" | null; installer: ConnectorInstaller; attempt: () => ConnectorAttempt; blocked: () => boolean; onClose: () => void; onSaved: () => Promise<void> }) {
  const mode = signal<ConnectorMode>("command");
  const name = signal(""); const command = signal(""); const url = signal("");
  const environment = signal(""); const headers = signal(""); const config = signal("");
  const reveal = signal(false); const notice = signal("");
  let alive = true;
  const clear = () => { name.set(""); command.set(""); url.set(""); environment.set(""); headers.set(""); config.set(""); reveal.set(false); notice.set(""); mode.set("command"); };
  effect(() => { props.kind; untracked(clear); });
  cleanup(() => { alive = false; clear(); });
  const prepared = computed((): { request: ConnectorRequest | null; error: string } => {
    if (!props.kind) return { request: null, error: "" };
    try {
      return { request: props.kind === "import" ? importConnectorRequest(config()) : customConnectorRequest(name(), mode(), mode() === "command" ? command() : url(), mode() === "command" ? environment() : headers()), error: "" };
    } catch (failure) { return { request: null, error: failure instanceof Error ? failure.message : "配置预检失败。" }; }
  });
  const pending = () => props.attempt().state === "pending";
  const disabled = () => props.blocked() || props.attempt().state === "pending" || props.attempt().state === "unknown" || !props.client.online();
  const close = () => { if (!pending()) { clear(); props.onClose(); } };
  const save = async () => {
    const request = prepared().request; if (!request || disabled()) return;
    const kind = props.kind; notice.set("");
    const saved = await props.installer.submit(request);
    if (!alive || !saved) return;
    clear();
    if (props.kind === kind) props.onClose();
    try { await props.onSaved(); } catch { if (alive) notice.set("安装回执已确认，但列表刷新失败；请稍后手动刷新。不要因此重复安装。"); }
  };
  return <Dialog title={props.kind === "import" ? "导入 MCP 配置" : "添加 Connector"} open={props.kind !== null} onOpenChange={open => { if (!open) close(); }} footer={<><Button label="取消" disabled={pending()} onPress={close} /><Button label="安装" testID="connector-submit" variant="primary" disabled={disabled() || !prepared().request} onPress={() => void save()} /></>}>
    <Scroll testID="connector-fields" class="min-h-0 shrink max-h-[320px]" contentClass="gap-3">
      <If when={props.kind === "connector"}>
        <Tabs label="Connector 连接方式" value={mode()} onChange={value => { if (!pending()) mode.set(value === "url" ? "url" : "command"); }} items={[{ id: "command", title: "启动命令" }, { id: "url", title: "HTTPS URL" }]} />
        <Field label="名称" testID="connector-name" value={name()} onChange={name.set} disabled={pending()} />
        <If when={mode() === "command"} else={<>
          <Field label="HTTPS URL" testID="connector-url" value={url()} onChange={url.set} placeholder="https://example.com/mcp" disabled={pending()} description="当前桥仅支持 HTTPS；这里不会发起连通检查或自动登录。" />
          <If when={reveal()} else={<Text testID="connector-values-hidden" class="text-sm text-muted-foreground">请求头已隐藏。点击“显示配置值”可明文编辑。</Text>}><Field label="请求头" testID="connector-headers" value={headers()} onChange={headers.set} multiline disabled={pending()} description="可选，每行 Name: value；名称不区分大小写，重复项需先处理。" /></If>
        </>}>
          <Field label="启动命令" testID="connector-command" value={command()} onChange={command.set} disabled={pending()} description="在 Host 上执行；命令中的引号由 Host 解析，本地不执行。" />
          <If when={reveal()} else={<Text testID="connector-values-hidden" class="text-sm text-muted-foreground">环境变量已隐藏。点击“显示配置值”可明文编辑。</Text>}><Field label="环境变量" testID="connector-environment" value={environment()} onChange={environment.set} multiline disabled={pending()} description="可选，每行 KEY=value；只在首次等号处分隔。" /></If>
        </If>
      </If>
      <If when={props.kind === "import"}><If when={reveal()} else={<Text testID="connector-values-hidden" class="text-sm text-muted-foreground">MCP JSON 已隐藏。点击“显示配置值”可明文粘贴或编辑；预览只显示名称、类型和数量。</Text>}><Field label="MCP JSON" testID="connector-config" value={config()} onChange={config.set} multiline disabled={pending()} description="支持 mcpServers / servers / context_servers、无包装映射和单项。结构预检不会访问 Host。" /></If></If>
      <Button label={reveal() ? "隐藏配置值" : "显示配置值"} disabled={pending()} onPress={() => reveal.update(value => !value)} />
      <If when={prepared().error}><Text role="alert" testID="connector-preflight-error" class="text-sm text-destructive">{prepared().error}</Text></If>
      <If when={prepared().request}><View testID="connector-preview" class="gap-2 rounded-md border border-border bg-muted p-3">
        <Text class="text-sm font-medium text-foreground">{`待安装 ${prepared().request?.preview.length ?? 0} 项`}</Text>
        <Each of={prepared().request?.preview ?? []}>{item => <Text class="text-sm text-foreground">{`${item().name} · ${item().kind === "command" ? "命令" : "URL"} · 环境 ${item().environment} 项 / 请求头 ${item().headers} 项`}</Text>}</Each>
        <Text class="text-xs text-muted-foreground">预览不展示配置值。提交会在 Host 保存配置，远端服务可能进行认证探测；不会自动进入登录流程。未检查连接是否可用。</Text>
      </View></If>
    </Scroll>
    <If when={!props.client.online()}><Text role="alert" class="text-sm text-destructive">Host 未连接，本次不能提交。</Text></If>
    <If when={props.attempt().message}><Text testID="connector-attempt" role={props.attempt().state === "unknown" || props.attempt().state === "failed" ? "alert" : "summary"} class={`text-sm ${props.attempt().state === "unknown" || props.attempt().state === "failed" ? "text-destructive" : "text-muted-foreground"}`}>{props.attempt().message}</Text></If>
    <If when={notice()}><Text role="alert" class="text-sm text-destructive">{notice()}</Text></If>
  </Dialog>;
}

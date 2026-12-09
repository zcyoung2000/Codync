import { cleanup, List, Scroll, signal, Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { array, object, string, type FeatureClient, type JsonObject } from "../contracts";
import { createMutation, createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Card, Empty, Markdown } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { Tabs } from "../../ui/Tabs";
import { ConnectorEditor } from "./ConnectorEditor";
import { ConnectorInstaller } from "./connectors";
import { ExtensionActions } from "./actions";
import { ConnectorSourceEditor } from "./ConnectorSourceEditor";
import { ConnectorSignIn } from "./ConnectorSignIn";
import { hasCuratedAgent } from "../bots/capabilities";

export function ExtensionsPage(props: { client: FeatureClient }) {
  const tab = signal("agents");
  const query = signal("");
  const installedView = signal(false);
  const hello = createRead(props.client, "hello", () => ({}));
  const installed = createRead(props.client, "connectors", () => tab() === "connectors" ? {} : null);
  const skills = createRead(props.client, "skills", () => tab() === "skills" ? {} : null);
  const installedConnectors = createRead(props.client, "connectors", () => installedView() ? {} : null);
  const installedSkills = createRead(props.client, "skills", () => installedView() ? {} : null);
  const logins = createRead(props.client, "credentialLogins", () => tab() === "logins" ? {} : null);
  const catalog = signal<JsonObject[]>([]);
  const next = signal<string | null>(null);
  const loading = signal(false);
  const error = signal("");
  const sheet = signal<"connector" | "skill" | "import" | "install" | "agent" | "details" | null>(null);
  const selected = signal<JsonObject>({});
  const name = signal("");
  const description = signal("");
  const source = signal("");
  const option = signal<string | null>(null);
  const inputs = signal<JsonObject>({});
  const details = signal("");
  const sourceEditor = signal<JsonObject | null>(null);
  const signIn = signal<JsonObject | null>(null);
  const mutation = createMutation(props.client, async () => { await Promise.all([installed.refresh(), skills.refresh(), installedConnectors.refresh(), installedSkills.refresh(), logins.refresh()]); });
  const connectorRevision = signal(0);
  const connectorInstaller = new ConnectorInstaller(props.client, () => connectorRevision.update(value => value + 1));
  const sourceActions = new ExtensionActions(props.client, () => connectorRevision.update(value => value + 1));
  const sourceAttempt = () => { connectorRevision(); return sourceActions.state(); };
  const connectorAttempt = () => { connectorRevision(); return connectorInstaller.state(); };
  const blocked = () => { connectorRevision(); return mutation.blocked() || connectorInstaller.blocked() || sourceActions.blocked(); };
  let request = 0;
  let alive = true;
  cleanup(() => { alive = false; request++; connectorInstaller.dispose(); sourceActions.dispose(); });
  const matches = (item: JsonObject) => `${string(item.name)} ${string(item.site)} ${string(item.description)}`.toLowerCase().includes(query().trim().toLowerCase());
  const shownItems = (): JsonObject[] => [...array(object((tab() === "connectors" ? installed : skills).value()).items).map(value => ({ ...object(value), installed: true })), ...catalog()].filter(matches);
  const load = async (append = false) => {
    const section = tab();
    if (!props.client.online() || !["connectors", "skills"].includes(section) || loading()) return;
    const ticket = ++request;
    const search = query().trim();
    const cursor = append ? next() : "";
    loading.set(true); error.set("");
    try {
      const value = object(await props.client.read(section === "connectors" ? "marketConnectors" : "marketSkills", section === "connectors" ? { search, cursor: cursor ?? "" } : {}));
      if (!alive || ticket !== request || tab() !== section || query().trim() !== search) return;
      const rows = array(value.items).map(object);
      const previous = append ? catalog() : [];
      const seen = new Set(previous.map(item => string(item.source ?? item.name)));
      catalog.set([...previous, ...rows.filter(item => { const key = string(item.source ?? item.name); if (!key || seen.has(key)) return false; seen.add(key); return true; })]);
      next.set(string(value.nextCursor) || null);
    } catch (failure) { if (alive && ticket === request) error.set(String(failure)); }
    finally { if (alive && ticket === request) loading.set(false); }
  };
  const chooseTab = (value: string) => { request++; loading.set(false); catalog.set([]); next.set(null); tab.set(value); query.set(""); error.set(""); };
  const begin = (kind: "connector" | "skill" | "import", item: JsonObject = {}) => { selected.set(item); name.set(""); description.set(""); source.set(""); inputs.set({}); sheet.set(kind); };
  const remove = async (method: string, item: JsonObject) => {
    const answer = await AlertDialog.show({ title: `移除“${string(item.name ?? item.site)}”？`, actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "remove", label: "移除", role: "destructive" }] });
    if (answer.action === "remove" && !blocked()) await mutation.run(method, { id: item.id ?? null }, "移除扩展");
  };
  const save = async () => {
    if (blocked()) return;
    const kind = sheet();
    let method = "";
    let body: JsonObject = {};
    if (kind === "skill") { method = "installSkill"; body = { name: name(), description: description(), instructions: source() }; }
    if (kind === "install") { method = "installConnector"; body = { registryName: selected().name ?? null, option: option(), inputs: inputs() }; }
    if (!method) return;
    const result = await mutation.run(method, body, "安装扩展");
    if (alive && result?.outcome === "succeeded") { sheet.set(null); inputs.set({}); source.set(""); }
  };
  const inspect = async (item: JsonObject) => {
    selected.set(item); details.set(""); sheet.set("details");
    try {
      const answer = object(await props.client.read("skillDetails", item.id ? { id: item.id } : { source: item.source ?? null }));
      if (alive && selected() === item && sheet() === "details") details.set(string(answer.markdown));
    } catch (failure) { if (alive && selected() === item) details.set(String(failure)); }
  };
  return <View class="flex-1 min-w-0">
    <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-3 border-b border-border px-5"><Text role="header" class="flex-1 text-base font-semibold text-foreground">Extensions</Text><Button label="已安装" variant="ghost" onPress={() => installedView.set(true)} /><If when={tab() === "connectors"}><Button label="添加 Connector…" disabled={blocked()} onPress={() => begin("connector")} /><Button label="导入配置…" disabled={blocked()} onPress={() => begin("import")} /></If><If when={tab() === "skills"}><Button label="创建 Skill…" disabled={blocked()} onPress={() => begin("skill")} /></If></View>
    <Tabs label="扩展类型" value={tab()} onChange={chooseTab} items={[{ id: "agents", title: "Agents" }, { id: "logins", title: "Logins" }, { id: "connectors", title: "Connectors" }, { id: "skills", title: "Skills" }]} />
    <View class="flex-row items-end gap-3 px-5 py-3"><View class="flex-1"><Field label="搜索扩展" value={query()} onChange={query.set} onSubmit={() => void load()} /></View><If when={tab() === "connectors" || tab() === "skills"}><Button label={loading() ? "正在搜索…" : "搜索目录"} disabled={loading() || !props.client.online()} onPress={() => void load()} /></If></View>
    <If when={tab() === "connectors"}><View class="flex-row items-center gap-3 px-5 pb-3"><Text class="flex-1 text-xs text-muted-foreground">配置只提交到当前 Host；安装不等于连接或登录成功。</Text><Button label="刷新已安装" disabled={!props.client.online() || installed.loading()} onPress={() => void installed.refresh()} /></View></If>
    <If when={connectorAttempt().message}><Text role={connectorAttempt().state === "unknown" || connectorAttempt().state === "failed" ? "alert" : "summary"} class={`px-5 pb-3 text-sm ${connectorAttempt().state === "unknown" || connectorAttempt().state === "failed" ? "text-destructive" : "text-muted-foreground"}`}>{connectorAttempt().message}</Text></If>
    <If when={sourceAttempt().message}><Text role={sourceAttempt().state === "unknown" || sourceAttempt().state === "failed" ? "alert" : "summary"} class="px-5 pb-3 text-sm text-foreground">{sourceAttempt().message}</Text></If>
    <If when={error() || mutation.error() || hello.error() || installed.error() || skills.error() || logins.error()}><Text role="alert" class="px-5 py-2 text-sm text-destructive">{error() || mutation.error() || hello.error() || installed.error() || skills.error() || logins.error()}</Text></If>
    <If when={tab() === "agents"}><List each={array(object(hello.value()).backends).map(object).filter(item => (item.available === true || item.installed === true || hasCuratedAgent(item)) && matches(item))} class="flex-1" contentClass="gap-3 p-5" keyExtractor={item => string(item.id)} estimatedItemSize={130} empty={<Empty title={hello.loading() ? "正在读取 Agents…" : "没有可用 Agent"} />}>
      {item => <Card title={string(item().name)}><Text class="text-sm text-muted-foreground">{string(item().description)}</Text><Text class="text-sm text-foreground">{item().available === true ? "可用" : item().installed === true ? "已安装" : "未安装"}</Text><Button label="检查 Agent 登录" disabled={blocked()} onPress={() => { const backend = string(item().id); const captured = item(); selected.set(captured); details.set(""); sheet.set("agent"); void mutation.run("agentAuth", { backend }, "检查 Agent 登录").then(result => { if (alive && selected() === captured && sheet() === "agent") details.set(result?.outcome === "succeeded" ? string(object(result.value).detail) || (object(result.value).signedIn === true ? "已登录" : "尚未登录") : result?.message || "登录状态未确认。"); }); }} /></Card>}
    </List></If>
    <If when={tab() === "logins"}><List each={array(object(logins.value()).items).map(object).filter(matches)} class="flex-1" contentClass="gap-3 p-5" keyExtractor={item => string(item.id)} estimatedItemSize={96} empty={<Empty title="没有保存的登录" />}>
      {item => <Card title={string(item().site)}><Text class="text-sm text-muted-foreground">{string(item().username)}</Text><Button label="移除登录…" disabled={blocked()} onPress={() => void remove("credentialRemoveLogin", item())} /></Card>}
    </List></If>
    <If when={tab() === "connectors" || tab() === "skills"}><List each={shownItems()}
      class="flex-1" contentClass="gap-3 p-5" keyExtractor={item => `${item.installed ? "installed" : "catalog"}:${string(item.id ?? item.source ?? item.name)}`} estimatedItemSize={150}
      empty={<Empty title={props.client.online() ? "尚未安装扩展" : "Host 未连接"} description="搜索官方目录，或添加自己的 Connector 和 Skill。" />}
      footer={<If when={next()}><Button label="加载更多" disabled={loading()} onPress={() => void load(true)} /></If>}>
      {item => <Card title={string(item().title ?? item().name)}><Text class="text-sm text-muted-foreground">{string(item().description)}</Text>
        <If when={tab() === "connectors" && item().installed === true}><Text class="text-xs text-muted-foreground">{item().auth === "signedIn" ? "Host 当前投影：已登录" : item().auth === "signedOut" ? "Host 当前投影：尚未登录" : "Host 当前投影：无需登录或未提供状态"}</Text></If>
        <View class="flex-row flex-wrap gap-2">
        <If when={tab() === "connectors" && item().installed === true && !item().registryName && ["local", "remote"].includes(string(item().kind))}><Button label="编辑源配置…" testID={`connector-edit-${string(item().id)}`} disabled={blocked()} onPress={() => sourceEditor.set(item())} /></If>
        <If when={tab() === "connectors" && item().installed === true && (item().auth === "signedOut" || item().canSignIn === true)}><Button label="登录 Connector…" testID={`connector-login-${string(item().id)}`} disabled={blocked() || !props.client.connectorOauth} onPress={() => signIn.set(item())} /></If>
        <If when={tab() === "skills"}><Button label="查看说明" onPress={() => void inspect(item())} /></If>
        <If when={item().installed === true} else={<Button label="安装…" disabled={blocked()} onPress={() => {
          if (tab() === "skills") void mutation.run("installSkill", { source: item().source ?? null }, "安装 Skill");
          else { selected.set(item()); option.set(string(object(array(item().options)[0]).id) || null); inputs.set({}); sheet.set("install"); }
        }} />}><Button label="移除…" disabled={blocked()} onPress={() => void remove(tab() === "skills" ? "removeSkill" : "removeConnector", item())} /></If>
      </View></Card>}
    </List></If>
    <Each of={sourceEditor() ? [sourceEditor()!] : []} key={item => string(item.id)}>{item => <ConnectorSourceEditor client={props.client} original={item()} actions={sourceActions} blocked={blocked} onClose={() => sourceEditor.set(null)} onSaved={installed.refresh} />}</Each>
    <Each of={signIn() ? [signIn()!] : []} key={item => string(item.id)}>{item => <ConnectorSignIn client={props.client} item={item()} actions={sourceActions} blocked={blocked} onClose={() => signIn.set(null)} onRefresh={installed.refresh} />}</Each>
    <ConnectorEditor client={props.client} kind={sheet() === "connector" ? "connector" : sheet() === "import" ? "import" : null} installer={connectorInstaller} attempt={connectorAttempt} blocked={blocked} onClose={() => sheet.set(null)} onSaved={installed.refresh} />
    <Dialog title={sheet() === "skill" ? "创建 Skill" : "安装 Connector"} open={["skill", "install"].includes(sheet() ?? "")} onOpenChange={open => { if (!open) { sheet.set(null); inputs.set({}); } }} footer={<><Button label="取消" onPress={() => sheet.set(null)} /><Button label="安装" variant="primary" disabled={blocked()} onPress={() => void save()} /></>}>
      <Scroll class="max-h-[480px]" contentClass="gap-3">
        <If when={sheet() === "skill"}><Field label="名称" value={name()} onChange={name.set} /><Field label="说明" value={description()} onChange={description.set} /><Field label="指令" value={source()} onChange={source.set} multiline /></If>
        <If when={sheet() === "install"}><Select label="安装方式" value={option()} items={array(selected().options).map(value => ({ value: string(object(value).id), title: string(object(value).label) }))} onChange={value => { option.set(value); inputs.set({}); }} />
          <Each of={array(object(array(selected().options).find(value => object(value).id === option())).inputs)}>{input => <Field label={string(object(input()).name)} description={string(object(input()).description)} masked={object(input()).secret === true} value={string(inputs()[string(object(input()).name)])} onChange={value => inputs.update(current => ({ ...current, [string(object(input()).name)]: value }))} />}</Each>
        </If><If when={mutation.error()}><Text role="alert" class="text-sm text-destructive">{mutation.error()}</Text></If>
      </Scroll>
    </Dialog>
    <Dialog title={string(selected().name, "扩展说明")} open={sheet() === "details" || sheet() === "agent"} onOpenChange={open => { if (!open) sheet.set(null); }} footer={<Button label="完成" onPress={() => sheet.set(null)} />}><Scroll class="max-h-[520px]"><Markdown text={details() || "正在读取…"} /><If when={sheet() === "agent"}><Text class="pt-3 text-sm text-muted-foreground">交互式安装与登录终端尚未接入。</Text></If></Scroll></Dialog>
    <Dialog title="已安装的 Connectors 与 Skills" open={installedView()} onOpenChange={open => installedView.set(open)} footer={<Button label="完成" onPress={() => installedView.set(false)} />}>
      <Scroll class="max-h-[520px]" contentClass="gap-4">
        <If when={installedConnectors.error() || installedSkills.error()}><Text role="alert" class="text-sm text-destructive">{installedConnectors.error() || installedSkills.error()}</Text></If>
        <If when={installedConnectors.loading() || installedSkills.loading()}><Text role="summary" class="text-sm text-muted-foreground">正在读取已安装扩展…</Text></If>
        <If when={!installedConnectors.loading() && !installedSkills.loading() && !array(object(installedConnectors.value()).items).length && !array(object(installedSkills.value()).items).length}>
          <Empty title="尚未安装 Connector 或 Skill" description="已安装的扩展会显示在这里。" />
        </If>
        <If when={array(object(installedConnectors.value()).items).length}>
          <View class="gap-2"><Text class="text-sm font-medium text-foreground">Connectors</Text>
            <Each of={array(object(installedConnectors.value()).items).map(object)}>{item => <Card title={string(item().name)}>
              <Text class="text-xs text-muted-foreground">{item().auth === "signedIn" ? "Host 当前投影：已登录" : item().auth === "signedOut" ? "Host 当前投影：尚未登录" : string(item().description, "登录状态未提供")}</Text>
              <View class="flex-row gap-2"><If when={item().auth === "signedOut" || item().canSignIn === true}><Button label="登录…" disabled={blocked() || !props.client.connectorOauth} onPress={() => { signIn.set(item()); installedView.set(false); }} /></If><Button label="移除…" variant="ghost" disabled={blocked()} onPress={() => void remove("removeConnector", item())} /></View>
            </Card>}</Each>
          </View>
        </If>
        <If when={array(object(installedSkills.value()).items).length}>
          <View class="gap-2"><Text class="text-sm font-medium text-foreground">Skills</Text>
            <Each of={array(object(installedSkills.value()).items).map(object)}>{item => <Card title={string(item().name)}>
              <Text class="text-xs text-muted-foreground">{string(item().description)}</Text>
              <View class="flex-row gap-2"><Button label="查看说明" onPress={() => { void inspect(item()); installedView.set(false); }} /><Button label="移除…" variant="ghost" disabled={blocked()} onPress={() => void remove("removeSkill", item())} /></View>
            </Card>}</Each>
          </View>
        </If>
      </Scroll>
    </Dialog>
  </View>;
}

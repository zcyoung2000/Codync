import { cleanup, computed, effect, Scroll, signal, Text, View } from "nsh";
import { array, object, string, type FeatureClient, type Json, type JsonObject } from "../contracts";
import { createMutation, createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Card, Markdown } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { Checkbox } from "../../ui/Checkbox";
import { decodeTemplate, portableTemplate, rebaseDraft } from "./template";
import { botAgentChoices, botLoginChoices, withBotLogin } from "./logins";
import { botApprovals, withBotApproval } from "./approvals";
import { botModels, customBotModelId, withBotModel, withBotModelOption, withCustomBotModel } from "./models";
import { addBotFallback, botFallbackChoices, moveBotFallback, removeBotFallback } from "./fallbacks";
import { FallbackEditor } from "./FallbackEditor";
import { advisorLoginChoices, withAdvisor, withAdvisorLogin, withAdvisorModel } from "./advisor";
import { botCompaction } from "./compaction";
import { botProjects, withDefaultBotProject, withoutBotProject } from "./projects";
import { defaultGroupName } from "./group-name";
import { BOT_AVATAR_COLORS, BOT_AVATAR_SHAPES, newBotAvatar } from "./avatar";
import { botSupportsTeamManagement, fastModeRefusal, fastModeVisible, fitCompactionSize, parseCompactionSize } from "./capabilities";

const editableFields = ["name", "description", "backend", "command", "loginProfile", "cwd", "permission", "mode", "model", "modelOptions", "fastMode", "fallbacks", "selfFallbacks", "threadAgent", "threadFallbacks", "pinned", "section", "hidden", "notify", "connectors", "skills", "computer", "manageTeam", "offeredToNetwork", "reachableByAssistants", "sharedMemory", "harnessMemory", "compaction", "maxThreads", "threadWorktrees", "slowNearLimit", "projects", "worktreeMode", "sharedFolders", "avatarColor", "avatarShape"];

export function BotEditor(props: { client: FeatureClient; bot: JsonObject | null; bots: JsonObject[]; group?: boolean; onClose: () => void }) {
  const capturedId = string(props.bot?.id);
  const draft = signal<JsonObject>(props.bot ? { ...props.bot, cwd: props.bot.managedWorkspace ? "" : props.bot.cwd ?? "" } : {
    ...(props.group ? {} : newBotAvatar()), name: "", description: "", backend: "claude", cwd: "", permission: "ask", mode: "auto",
  });
  const members = signal<string[]>(array(props.bot?.members).map(member => string(member)));
  const hello = createRead(props.client, "hello", () => ({}));
  const plugins = createRead(props.client, "connectors", () => ({}));
  const skills = createRead(props.client, "skills", () => ({}));
  const viewingSkill = signal<JsonObject | null>(null);
  const skillDetails = createRead(props.client, "skillDetails", () => {
    const id = string(viewingSkill()?.id);
    return id ? { id } : null;
  });
  const models = createRead(props.client, "agentModels", () => draft().backend ? { backend: draft().backend ?? null, loginProfile: draft().loginProfile ?? null } : null);
  const advisorModels = createRead(props.client, "agentModels", () => {
    const agent = object(draft().threadAgent);
    return string(agent.backend) && agent.backend !== "custom" ? { backend: agent.backend, loginProfile: agent.loginProfile ?? null } : null;
  });
  const hasNetworkSettings = computed(() => !(props.group || props.bot?.kind === "group")
    && (typeof draft().offeredToNetwork === "boolean" || typeof draft().reachableByAssistants === "boolean"));
  const network = createRead(props.client, "networkView", () => hasNetworkSettings() ? {} : null);
  const mutation = createMutation(props.client);
  const notice = signal("");
  const customModelInput = signal("");
  const customCompactionInput = signal("");
  const advisorCustomModelInput = signal("");
  const advisorModelIdentity = () => JSON.stringify([object(draft().threadAgent).backend ?? null, object(draft().threadAgent).loginProfile ?? null]);
  const advisorCustomModelInputIdentity = signal(advisorModelIdentity());
  const advanced = signal(false);
  const fallbackOrder = signal(0);
  const threadFallbackOrder = signal(0);
  const templateOpen = signal(false);
  const templateSource = signal("");
  const templatePreview = signal<JsonObject | null>(null);
  const templateGeneration = signal(0);
  let previewGeneration = 0;
  let previous = props.bot ?? {};
  let previousAdvisorIdentity = advisorModelIdentity();
  let disposed = false;
  cleanup(() => { disposed = true; });
  effect(() => {
    const current = props.client.botConfig();
    if (!capturedId || current.id !== capturedId) return;
    draft.update(value => rebaseDraft(value, previous, current));
    previous = current;
  });
  effect(() => {
    const identity = advisorModelIdentity();
    if (identity !== previousAdvisorIdentity) {
      previousAdvisorIdentity = identity;
      advisorCustomModelInput.set("");
      advisorCustomModelInputIdentity.set(identity);
    }
  });
  const change = (key: string, value: Json) => { if (key === "fallbacks") fallbackOrder.update(value => value + 1); draft.update(current => ({ ...current, [key]: value })); templateGeneration.update(value => value + 1); templatePreview.set(null); };
  const chooseLogin = (backend: string, login: string | null) => { customModelInput.set(""); fallbackOrder.update(value => value + 1); draft.update(current => withBotLogin(current, backend, login)); templateGeneration.update(value => value + 1); templatePreview.set(null); };
  const editFallback = (index: number, expected: JsonObject, next: JsonObject) => {
    if (mutation.blocked() || array(draft().fallbacks)[index] !== expected || next === expected) return;
    const fallbacks = [...array(draft().fallbacks)];
    fallbacks[index] = next;
    draft.update(current => ({ ...current, fallbacks }));
    templateGeneration.update(value => value + 1);
    templatePreview.set(null);
  };
  const editThreadFallback = (index: number, expected: JsonObject, next: JsonObject) => {
    const current = array(draft().threadFallbacks);
    if (mutation.blocked() || current[index] !== expected || next === expected) return;
    const threadFallbacks = [...current];
    threadFallbacks[index] = next;
    draft.update(value => ({ ...value, threadFallbacks }));
    templateGeneration.update(value => value + 1);
    templatePreview.set(null);
  };
  const approvals = () => botApprovals(draft(), object(models.value()));
  const chooseApproval = (id: string | null) => {
    if (!id || !approvals().choices.some(choice => choice.id === id)) return;
    draft.update(current => withBotApproval(current, id));
    templateGeneration.update(value => value + 1);
    templatePreview.set(null);
  };
  const group = () => props.group || props.bot?.kind === "group";
  const groupName = () => defaultGroupName(members(), props.bots);
  const supportsManageTeam = () => botSupportsTeamManagement(props.bots);
  const changeAvatar = (field: "avatarShape" | "avatarColor", value: string | null) => {
    if (group() || mutation.blocked() || capturedId && props.client.botConfig().id !== capturedId || !value) return;
    const allowed = field === "avatarShape" ? BOT_AVATAR_SHAPES.includes(value) : BOT_AVATAR_COLORS.some(color => color.value === value);
    if (allowed && draft()[field] !== value) change(field, value);
  };
  const savedSlowNearLimit = () => {
    const current = props.client.botConfig();
    return capturedId && current.id === capturedId && typeof current.slowNearLimit === "boolean" ? current.slowNearLimit : null;
  };
  const supportsMaxThreads = () => {
    const current = props.client.botConfig();
    return !!capturedId && current.id === capturedId && Object.prototype.hasOwnProperty.call(current, "maxThreads")
      && (current.maxThreads === null || typeof current.maxThreads === "number");
  };
  const savedBot = () => {
    const current = props.client.botConfig();
    return capturedId && current.id === capturedId ? current : {};
  };
  const supportsThreadWorktrees = () => {
    const current = savedBot();
    return !hello.loading() && !hello.error() && object(hello.value()).projects !== true
      && current.gitRepo === true && current.managedWorkspace !== true && typeof current.threadWorktrees === "boolean";
  };
  const supportsFallbacks = () => {
    const current = props.client.botConfig();
    return !!capturedId && current.id === capturedId && typeof current.selfFallbacks === "boolean";
  };
  const compaction = () => {
    const current = savedBot();
    return capturedId && current.id === capturedId ? botCompaction(current, draft()) : null;
  };
  const supportsProjects = () => {
    if (hello.loading() || hello.error() || object(hello.value()).projects !== true) return false;
    const current = props.client.botConfig();
    return !capturedId || current.id === capturedId && botProjects(current) !== null;
  };
  const editProject = (path: string, makeDefault: boolean) => {
    if (mutation.blocked() || !supportsProjects()) return;
    const next = makeDefault ? withDefaultBotProject(draft(), path) : withoutBotProject(draft(), path);
    const projects = botProjects(next);
    if (next !== draft() && projects !== null) change("projects", projects);
  };
  const modelPicker = () => botModels(draft(), object(models.value()));
  const advisorPicker = () => botModels(object(draft().threadAgent), object(advisorModels.value()));
  const advisorFallbackDraft = () => {
    const threadAgent = object(draft().threadAgent);
    return { ...draft(), backend: threadAgent.backend ?? null, loginProfile: threadAgent.loginProfile ?? null, fallbacks: array(draft().threadFallbacks) };
  };
  const supportsAdvisor = () => {
    const current = props.client.botConfig();
    return !!capturedId && current.id === capturedId && Array.isArray(current.threadFallbacks);
  };
  const changeModel = (next: JsonObject) => {
    if (next === draft()) return;
    draft.set(next);
    templateGeneration.update(value => value + 1);
    templatePreview.set(null);
  };
  const chooseCustomModel = () => {
    if (mutation.blocked() || capturedId && props.client.botConfig().id !== capturedId) return;
    const next = withCustomBotModel(draft(), object(models.value()), customModelInput());
    if (next === draft()) return;
    changeModel(next);
    customModelInput.set("");
  };
  const chooseAdvisorCustomModel = () => {
    if (mutation.blocked() || !supportsAdvisor()) return;
    const threadAgent = object(draft().threadAgent);
    if (!string(threadAgent.backend) || threadAgent.backend === "custom"
      || advisorCustomModelInputIdentity() !== advisorModelIdentity()) return;
    const next = withCustomBotModel(threadAgent, object(advisorModels.value()), advisorCustomModelInput());
    if (next === threadAgent) return;
    changeModel(withAdvisorModel(draft(), next));
    advisorCustomModelInput.set("");
  };
  const chooseAdvisorLogin = (backend: string, loginProfile: string | null) => {
    if (mutation.blocked() || !supportsAdvisor()) return;
    const next = withAdvisorLogin(draft(), backend, loginProfile);
    if (next === draft()) return;
    advisorCustomModelInput.set("");
    threadFallbackOrder.update(value => value + 1);
    changeModel(next);
  };
  const submit = async () => {
    const name = string(draft().name).trim() || (group() ? groupName() : "");
    if (!name || (group() && members().length < 1)) { notice.set(group() ? "群聊至少选择一个 Bot，或填写名称。" : "请填写名称。"); return; }
    if (capturedId && props.client.botConfig().id !== capturedId) { notice.set("当前 Bot 已变化，草稿保留，本次未保存。"); return; }
    const payload: JsonObject = {};
    for (const field of editableFields) if (draft()[field] !== undefined) payload[field] = draft()[field];
    payload.name = name;
    if (capturedId) payload.id = capturedId;
    if (group()) { payload.kind = "group"; payload.members = members(); }
    if (payload.backend !== "custom") payload.command = null;
    const method = capturedId ? "updateBot" : "createBot";
    const result = await mutation.run(method, payload, capturedId ? "保存 Bot" : "创建 Bot");
    if (!disposed && result?.outcome === "succeeded") props.onClose();
  };
  const previewTemplate = () => {
    try { templatePreview.set(decodeTemplate(templateSource())); previewGeneration = templateGeneration(); notice.set(""); }
    catch (failure) { notice.set(String(failure)); }
  };
  return <Dialog title={capturedId ? "Bot 设置" : group() ? "新建群聊" : "新建 Bot"} open onOpenChange={open => { if (!open) props.onClose(); }} footer={<>
    <Button label="取消" onPress={props.onClose} /><Button label={mutation.pending() ? "正在保存…" : capturedId ? "保存" : "创建"} variant="primary" disabled={mutation.blocked()} onPress={() => void submit()} />
  </>}>
    <Scroll class="max-h-[580px]" contentClass="gap-4">
      <Field label="名称" value={string(draft().name)} placeholder={group() ? groupName() || "可选；默认使用成员名称" : undefined}
        onChange={value => change("name", value)} onSubmit={() => void submit()} />
      <Field label="说明" value={string(draft().description)} onChange={value => change("description", value)} multiline />
      <If when={!group()}><Card title="Bot 外观">
        <Select label="头像形状" value={string(draft().avatarShape) || null} disabled={mutation.blocked()}
          items={BOT_AVATAR_SHAPES.map(shape => ({ value: shape, title: shape }))}
          onChange={value => changeAvatar("avatarShape", value)} />
        <Select label="头像颜色" value={string(draft().avatarColor) || null} disabled={mutation.blocked()}
          items={BOT_AVATAR_COLORS.map(color => ({ value: color.value, title: color.title }))}
          onChange={value => changeAvatar("avatarColor", value)} />
      </Card></If>
      <If when={group()}>
        <Card title="群聊成员"><Each of={props.bots.filter(bot => bot.kind !== "group" && bot.plain !== true)}>{bot => <Checkbox label={string(bot().name)} checked={members().includes(string(bot().id))} onChange={checked => members.update(current => checked ? [...current, string(bot().id)] : current.filter(id => id !== bot().id))} />}</Each></Card>
      </If>
      <If when={!group()}>
        <Select label="Agent" value={string(draft().backend)} items={botAgentChoices(object(hello.value()), string(draft().backend))} onChange={value => { if (value) chooseLogin(value, null); }} />
        <If when={draft().backend === "custom"}><Field label="Agent 命令" value={string(draft().command)} placeholder="ACP 命令，例如 my-agent --acp" onChange={value => change("command", value || null)} /></If>
        <Select label="登录身份" value={JSON.stringify(draft().loginProfile ?? null)} items={botLoginChoices(object(hello.value()), draft())} disabled={mutation.blocked()} onChange={value => {
          if (mutation.blocked() || capturedId && props.client.botConfig().id !== capturedId) return;
          const choice = botLoginChoices(object(hello.value()), draft()).find(item => item.value === value);
          if (choice) chooseLogin(string(draft().backend), choice.loginProfile);
        }} />
        <Select label="模型" value={modelPicker().value} items={modelPicker().choices} onChange={value => { if (value !== null) changeModel(withBotModel(draft(), object(models.value()), value)); }} />
        <Field label="其他模型 ID" value={customModelInput()} disabled={mutation.blocked()} onChange={customModelInput.set} onSubmit={chooseCustomModel}
          placeholder="输入 Agent 支持的模型 ID" description="目录未列出模型时，也可以按 ID 指定。选择后仍需保存 Bot 设置。" />
        <Button label="使用此模型 ID" disabled={mutation.blocked() || customBotModelId(draft(), object(models.value()), customModelInput()) === null} onPress={chooseCustomModel} />
        <Each of={modelPicker().options}>{option => <Select label={option().name} value={option().value} items={option().items}
          onChange={value => { if (value !== null) changeModel(withBotModelOption(draft(), option(), value)); }} />}</Each>
        <Field label="工作目录" value={string(draft().cwd)} onChange={value => change("cwd", value)} placeholder="由 Host 创建独立目录" />
        <If when={supportsProjects()}><Card title="项目目录">
          <Text class="text-xs text-muted-foreground">线程从默认项目开始工作；你仍可要求 Bot 在其他目录工作。</Text>
          <Each of={(botProjects(draft()) ?? []).map((path, index) => ({ path, index }))} key={row => row.index}>{row => <View class="gap-2">
            <Text class="text-sm">{row().path}</Text>
            <View class="flex-row gap-2">
              <If when={row().index === 0} else={<Button label="设为默认" variant="ghost" disabled={mutation.blocked()} onPress={() => editProject(row().path, true)} />}><Text class="text-xs text-muted-foreground">默认项目</Text></If>
              <Button label="移除项目" variant="ghost" disabled={mutation.blocked()} onPress={() => editProject(row().path, false)} />
            </View>
          </View>}</Each>
          <Field label="项目路径（手动输入，每行一个）" value={(botProjects(draft()) ?? []).join("\n")} onChange={value => {
            if (!mutation.blocked() && supportsProjects()) change("projects", value.split("\n").map(path => path.trim()).filter(Boolean));
          }} multiline />
        </Card></If>
        <Select label="权限" value={approvals().selected.id} items={approvals().choices.map(choice => ({ value: choice.id, title: choice.label }))} onChange={chooseApproval} />
        <Text class="text-xs text-muted-foreground">{[approvals().selected.note, approvals().selected.detail].filter(Boolean).join(" ")}</Text>
        <If when={fastModeVisible(savedBot(), draft(), object(models.value()))}><Switch label="Fast mode" checked={draft().fastMode === true} disabled={mutation.blocked()} onChange={value => change("fastMode", value)} /></If>
        <If when={fastModeRefusal(savedBot(), draft())}><Text class="text-xs text-muted-foreground">{fastModeRefusal(savedBot(), draft())}</Text></If>
        <If when={supportsMaxThreads()}>
          <Select label="并行线程" value={draft().maxThreads === null ? "unlimited" : String(draft().maxThreads ?? 1)} items={[1, 2, 3, 4, 5, 6].map(value => ({ value: String(value), title: String(value) })).concat([{ value: "unlimited", title: "不限制" }])} onChange={value => change("maxThreads", value === "unlimited" ? null : Number(value))} />
        </If>
        <If when={savedSlowNearLimit() !== null}>
          <Switch label="接近用量上限时放慢" checked={(draft().slowNearLimit ?? savedSlowNearLimit()) === true} onChange={value => change("slowNearLimit", value)} />
          <Text class="text-xs text-muted-foreground">Agent 用量超过 75% 时一次只运行一个 thread；关闭后按并行线程设置运行。</Text>
        </If>
        <If when={supportsThreadWorktrees()}><Switch label="每个线程使用独立 worktree" checked={(draft().threadWorktrees ?? savedBot().threadWorktrees) === true} disabled={mutation.blocked()} onChange={value => {
          if (!mutation.blocked() && supportsThreadWorktrees()) change("threadWorktrees", value);
        }} /><Text class="text-xs text-muted-foreground">此仓库中并行运行的线程各自使用独立分支。</Text></If>
        <Select label="Git worktree" value={string(draft().worktreeMode, "sideBySide")} items={[{ value: "off", title: "不使用" }, { value: "sideBySide", title: "并行时使用" }, { value: "always", title: "始终使用" }]} onChange={value => change("worktreeMode", value)} />
        <Card title="Connectors"><Each of={array(object(plugins.value()).items)}>{plugin => <Checkbox label={string(object(plugin()).name)} checked={array(draft().connectors).includes(object(plugin()).id ?? null)} onChange={checked => change("connectors", checked ? [...array(draft().connectors), object(plugin()).id ?? null] : array(draft().connectors).filter(id => id !== object(plugin()).id))} />}</Each></Card>
        <Card title="Skills"><Each of={array(object(skills.value()).items)}>{skill => <View class="flex-row items-center gap-3">
          <View class="flex-1"><Checkbox label={string(object(skill()).name)} checked={array(draft().skills).includes(object(skill()).id ?? null)} onChange={checked => change("skills", checked ? [...array(draft().skills), object(skill()).id ?? null] : array(draft().skills).filter(id => id !== object(skill()).id))} /></View>
          <Button label={`关于 ${string(object(skill()).name)}`} variant="ghost" disabled={!string(object(skill()).id)} onPress={() => viewingSkill.set(object(skill()))} />
        </View>}</Each></Card>
        <Switch label="电脑操作权限" checked={draft().computer === true} onChange={value => change("computer", value)} />
        <If when={supportsManageTeam()}><Switch label="管理 Bot 团队" checked={draft().manageTeam === true} disabled={mutation.blocked()} onChange={value => {
          if (mutation.blocked() || !supportsManageTeam() || capturedId && props.client.botConfig().id !== capturedId) return;
          change("manageTeam", value);
        }} /></If>
        <If when={hasNetworkSettings()}><Card title="网络可见性">
          <Button label={network.loading() ? "正在读取网络…" : "刷新网络状态"} disabled={network.loading() || !props.client.online()} onPress={() => void network.refresh()} />
          <If when={network.error()}><Text role="alert" class="text-sm text-destructive">{network.error()}</Text></If>
          <If when={typeof draft().offeredToNetwork === "boolean" && object(network.value()).joined === true}>
            <Switch label="对网络中的 Bot 可见" checked={draft().offeredToNetwork === true} disabled={mutation.blocked() || network.loading() || !!network.error()} onChange={value => change("offeredToNetwork", value)} />
            <Text class="text-xs text-muted-foreground">你其他电脑上的 Bot 可以看到此 Bot 并给它发消息。</Text>
          </If>
          <If when={typeof draft().reachableByAssistants === "boolean" && object(network.value()).assistants === true}>
            <Switch label="允许云端助手联系" checked={draft().reachableByAssistants === true} disabled={mutation.blocked() || network.loading() || !!network.error()} onChange={value => change("reachableByAssistants", value)} />
            <Text class="text-xs text-muted-foreground">你 Codync 账户中的 ChatGPT 或 Claude 可以看到此 Bot 并给它发消息。</Text>
          </If>
        </Card></If>
        <Switch label="通知" checked={draft().notify !== false} onChange={value => change("notify", value)} />
        <Field label="侧栏分组" value={string(draft().section)} onChange={value => change("section", value || null)} />
        <If when={supportsFallbacks()}><Card title="降级 Agent">
          <Text class="text-xs text-muted-foreground">当前 Agent 用量耗尽、受限或无法启动时，按顺序尝试下一个 Agent；聊天、记忆和工作目录保持不变。</Text>
          <Text class="text-xs text-muted-foreground">使用 API key 的降级 Agent 可能产生费用。</Text>
          <If when={array(draft().fallbacks).length === 0}><Text class="text-sm text-muted-foreground">尚未配置降级 Agent。</Text></If>
          <Each of={array(draft().fallbacks).map((_, index) => ({ id: `${fallbackOrder()}:${index}`, index }))} key={row => row.id}>{(row, index) => <View class="gap-2">
            <FallbackEditor client={props.client} draft={draft} hello={() => object(hello.value())} index={row().index} blocked={mutation.blocked} onChange={(expected, next) => editFallback(row().index, expected, next)} />
            <View class="flex-row gap-2"><Button label="上移" variant="ghost" disabled={mutation.blocked() || index() === 0} onPress={() => change("fallbacks", moveBotFallback(draft(), index(), -1).fallbacks ?? [])} />
              <Button label="下移" variant="ghost" disabled={mutation.blocked() || index() === array(draft().fallbacks).length - 1} onPress={() => change("fallbacks", moveBotFallback(draft(), index(), 1).fallbacks ?? [])} />
              <Button label="移除" variant="ghost" disabled={mutation.blocked()} onPress={() => change("fallbacks", removeBotFallback(draft(), index()).fallbacks ?? [])} /></View>
          </View>}</Each>
          <Button label="添加降级 Agent" disabled={mutation.blocked() || array(draft().fallbacks).length >= 3 || botFallbackChoices(object(hello.value()), draft(), array(draft().fallbacks).length).length === 0} onPress={() => changeModel(addBotFallback(draft(), object(hello.value())))} />
          <Switch label="允许 Bot 调整降级链" checked={draft().selfFallbacks !== false} disabled={mutation.blocked()} onChange={value => change("selfFallbacks", value)} />
          <Text class="text-xs text-muted-foreground">Bot 可以自行修改此列表，例如按你的要求调整。</Text>
        </Card></If>
        <If when={supportsAdvisor()}><Card title="Advisor mode">
          <Text class="text-xs text-muted-foreground">聊天由 Agent 规划并分派工作；线程使用独立 Agent 及降级链。</Text>
          <Switch label="启用 Advisor mode" checked={!!draft().threadAgent} disabled={mutation.blocked()}
            onChange={enabled => { advisorCustomModelInput.set(""); threadFallbackOrder.update(value => value + 1); changeModel(withAdvisor(draft(), enabled, object(hello.value()))); }} />
          <If when={draft().threadAgent}>
            <Select label="线程 Agent" value={string(object(draft().threadAgent).backend)} items={botAgentChoices(object(hello.value()), string(object(draft().threadAgent).backend)).filter(item => item.value !== "custom")} disabled={mutation.blocked()} onChange={backend => {
              if (backend && backend !== object(draft().threadAgent).backend) chooseAdvisorLogin(backend, null);
            }} />
            <Select label="线程登录身份" value={JSON.stringify(object(draft().threadAgent).loginProfile ?? null)} items={advisorLoginChoices(object(hello.value()), object(draft().threadAgent))} disabled={mutation.blocked()} onChange={value => {
              const choice = advisorLoginChoices(object(hello.value()), object(draft().threadAgent)).find(item => item.value === value);
              if (choice) chooseAdvisorLogin(string(object(draft().threadAgent).backend), choice.loginProfile);
            }} />
            <Select label="线程模型" value={advisorPicker().value} items={advisorPicker().choices} disabled={mutation.blocked() || string(object(draft().threadAgent).backend) === "custom"}
              onChange={value => { if (value !== null) { advisorCustomModelInput.set(""); changeModel(withAdvisorModel(draft(), withBotModel(object(draft().threadAgent), object(advisorModels.value()), value))); } }} />
            <Field label="其他线程模型 ID" value={advisorCustomModelInput()} disabled={mutation.blocked() || !supportsAdvisor() || string(object(draft().threadAgent).backend) === "custom"}
              onChange={value => { advisorCustomModelInputIdentity.set(advisorModelIdentity()); advisorCustomModelInput.set(value); }} onSubmit={chooseAdvisorCustomModel}
              placeholder="输入线程 Agent 支持的模型 ID" description="目录未列出模型时，也可以按 ID 指定。选择后仍需保存 Bot 设置。" />
            <Button label="使用此线程模型 ID" disabled={mutation.blocked() || !supportsAdvisor() || string(object(draft().threadAgent).backend) === "custom"
              || customBotModelId(object(draft().threadAgent), object(advisorModels.value()), advisorCustomModelInput()) === null}
              onPress={chooseAdvisorCustomModel} />
            <Each of={advisorPicker().options}>{option => <Select label={option().name} value={option().value} items={option().items} disabled={mutation.blocked()}
              onChange={value => { if (value !== null) changeModel(withAdvisorModel(draft(), withBotModelOption(object(draft().threadAgent), option(), value))); }} />}</Each>
            <If when={array(draft().threadFallbacks).length === 0}><Text class="text-sm text-muted-foreground">尚未配置线程降级 Agent。</Text></If>
            <Each of={array(draft().threadFallbacks).map((_, index) => ({ id: `${threadFallbackOrder()}:${index}`, index }))} key={row => row.id}>{row => <View class="gap-2">
              <FallbackEditor client={props.client} draft={draft} hello={() => object(hello.value())} field="threadFallbacks" index={row().index} blocked={mutation.blocked} onChange={(expected, next) => editThreadFallback(row().index, expected, next)} />
              <View class="flex-row gap-2"><Button label="上移" variant="ghost" disabled={mutation.blocked() || row().index === 0} onPress={() => {
                const next = moveBotFallback(advisorFallbackDraft(), row().index, -1).fallbacks;
                if (next) { threadFallbackOrder.update(value => value + 1); change("threadFallbacks", next); }
              }} />
                <Button label="下移" variant="ghost" disabled={mutation.blocked() || row().index === array(draft().threadFallbacks).length - 1} onPress={() => {
                  const next = moveBotFallback(advisorFallbackDraft(), row().index, 1).fallbacks;
                  if (next) { threadFallbackOrder.update(value => value + 1); change("threadFallbacks", next); }
                }} />
                <Button label="移除" variant="ghost" disabled={mutation.blocked()} onPress={() => {
                  const next = removeBotFallback(advisorFallbackDraft(), row().index).fallbacks;
                  if (next) { threadFallbackOrder.update(value => value + 1); change("threadFallbacks", next); }
                }} /></View>
            </View>}</Each>
            <Button label="添加线程降级 Agent" disabled={mutation.blocked() || array(draft().threadFallbacks).length >= 3 || botFallbackChoices(object(hello.value()), advisorFallbackDraft(), array(draft().threadFallbacks).length).length === 0} onPress={() => {
              const next = addBotFallback(advisorFallbackDraft(), object(hello.value())).fallbacks;
              if (next) change("threadFallbacks", next);
            }} />
            <Text class="text-xs text-muted-foreground">线程用量耗尽或无法回答时，按顺序尝试下一个 Agent。</Text>
          </If>
        </Card></If>
        <If when={compaction()}><Card title="长聊天摘要">
          <Select label="摘要时机" value={compaction()?.value ?? null} items={compaction()?.choices ?? []} disabled={mutation.blocked()} onChange={value => {
            const current = compaction();
            if (mutation.blocked() || !current || typeof value !== "string" || !current.choices.some(choice => choice.value === value && !choice.disabled)) return;
            if (value === "off" || value === "early" || value === "nearLimit") change("compaction", value);
            else if (value.startsWith("tokens:")) {
              const tokens = Number(value.slice("tokens:".length));
              if (current.sizes?.presets.includes(tokens)) change("compaction", tokens);
            }
          }} />
          <Text class="text-xs text-muted-foreground">自动由 Agent 在聊天上下文满时生成摘要；提前由 Codync 更早生成摘要。</Text>
          <If when={compaction()?.sizes}><View class="gap-2"><Field label="自定义摘要阈值（K tokens）" value={customCompactionInput()} disabled={mutation.blocked()} onChange={customCompactionInput.set} onSubmit={() => {
            const current = compaction();
            const typed = parseCompactionSize(customCompactionInput());
            if (!mutation.blocked() && current?.sizes && typed !== null) {
              change("compaction", fitCompactionSize(current.sizes, typed));
              customCompactionInput.set("");
            }
          }} placeholder={`${Math.round((compaction()?.sizes?.min ?? 0) / 1000)}–${Math.round((compaction()?.sizes?.max ?? 0) / 1000)}`} /><Button label="应用自定义阈值" disabled={mutation.blocked() || !compaction()?.sizes || parseCompactionSize(customCompactionInput()) === null} onPress={() => {
            const current = compaction();
            const typed = parseCompactionSize(customCompactionInput());
            if (current?.sizes && typed !== null) {
              change("compaction", fitCompactionSize(current.sizes, typed));
              customCompactionInput.set("");
            }
          }} /></View></If>
          <If when={string(savedBot().compaction) === "nearLimit"}><Text class="text-xs text-muted-foreground">当前设置为“接近上限”，由 Host 根据当前模型窗口计算。</Text></If>
        </Card></If>
        <Button label="高级配置" variant="ghost" onPress={() => advanced.update(value => !value)} />
        <If when={advanced()}>
          <Field label="Fallback Agents（JSON）" value={JSON.stringify(draft().fallbacks ?? [], null, 2)} onChange={value => { try { change("fallbacks", JSON.parse(value)); notice.set(""); } catch { notice.set("Fallback JSON 尚未完成，保留原配置。"); } }} multiline />
          <Field label="共享目录（JSON）" value={JSON.stringify(draft().sharedFolders ?? {}, null, 2)} onChange={value => { try { change("sharedFolders", JSON.parse(value)); notice.set(""); } catch { notice.set("共享目录 JSON 尚未完成，保留原配置。"); } }} multiline />
        </If>
        <If when={!capturedId}><Button label="从模板配置…" onPress={() => templateOpen.set(true)} /></If>
      </If>
      <If when={notice() || mutation.error()}><Text role="alert" class="text-sm text-destructive">{notice() || mutation.error()}</Text></If>
    </Scroll>
    <Dialog title={string(viewingSkill()?.name, "Skill 说明")} open={viewingSkill() !== null} onOpenChange={open => { if (!open) viewingSkill.set(null); }} footer={<Button label="完成" onPress={() => viewingSkill.set(null)} />}>
      <Scroll class="max-h-[480px]" contentClass="gap-3">
        <If when={viewingSkill()?.description}><Text class="text-sm text-muted-foreground">{string(viewingSkill()?.description)}</Text></If>
        <Card title="指令">
          <If when={!props.client.online()}><Text class="text-sm text-muted-foreground">Host 未连接，暂时无法读取指令。</Text></If>
          <If when={skillDetails.loading()}><Text class="text-sm text-muted-foreground">正在读取…</Text></If>
          <If when={skillDetails.value() !== null}>
            <If when={string(object(skillDetails.value()).markdown)} else={<Text class="text-sm text-muted-foreground">没有指令。</Text>}><Markdown text={string(object(skillDetails.value()).markdown)} /></If>
          </If>
          <Text class="text-xs text-muted-foreground">Bot 会在使用该 Skill 前阅读这些指令。</Text>
        </Card>
        <If when={skillDetails.error()}><Text role="alert" class="text-sm text-destructive">{skillDetails.error()}</Text><Button label="重试读取" disabled={skillDetails.loading() || !props.client.online()} onPress={() => void skillDetails.refresh()} /></If>
      </Scroll>
    </Dialog>
    <Dialog title="模板配置" open={templateOpen()} onOpenChange={open => { templateOpen.set(open); templatePreview.set(null); }} footer={<>
      <Button label="取消" onPress={() => { templateOpen.set(false); templatePreview.set(null); }} />
      <Button label="预览模板" onPress={previewTemplate} />
      <Button label="应用到草稿" disabled={!templatePreview() || mutation.blocked()} onPress={() => {
        if (!templatePreview() || previewGeneration !== templateGeneration()) return;
        draft.set({ ...templatePreview(), name: draft().name ?? "" }); templatePreview.set(null); templateOpen.set(false); templateGeneration.update(value => value + 1);
      }} />
    </>}>
      <Select label="来源 Bot" value={null} items={props.bots.filter(bot => bot.kind !== "group" && !bot.plain).map(bot => ({ value: string(bot.id), title: string(bot.name) }))} onChange={id => {
        const source = props.bots.find(bot => bot.id === id); if (source) templateSource.set(JSON.stringify(portableTemplate(source), null, 2)); templatePreview.set(null);
      }} />
      <Field label="模板 JSON" value={templateSource()} onChange={value => { templateSource.set(value); templatePreview.set(null); }} multiline />
      <If when={templatePreview()}><Text style={{ userSelect: "text" }} class="max-h-32 text-xs text-muted-foreground">{JSON.stringify(templatePreview(), null, 2)}</Text></If>
    </Dialog>
  </Dialog>;
}

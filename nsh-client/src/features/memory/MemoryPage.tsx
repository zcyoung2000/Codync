import { cleanup, computed, effect, List, Scroll, signal, Text, untracked, View } from "nsh";
import type { FeatureClient } from "../contracts";
import { Button } from "../../ui/Button";
import { Badge, Card, Empty, Markdown } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Icon } from "../../ui/Icon";
import { Select } from "../../ui/Select";
import { Tabs } from "../../ui/Tabs";
import { MemoryController } from "./controller";
import { dreamsInfo, harnessInfo, harnessName } from "./info";
import { author, canRead, context, date, settingValue, type Fact, type Note, type Section, type Setting } from "./model";

type State = () => MemoryController;
type Row =
  | { id: string; kind: "fact"; fact: Fact }
  | { id: string; kind: "note"; note: Note; shared: boolean; cap: number }
  | { id: string; kind: "caption"; title: string; detail: string }
  | { id: string; kind: "change"; text: string; added: boolean }
  | { id: string; kind: "file"; text: string };

function rows(model: MemoryController): Row[] {
  const memory = model.view;
  if (!memory) return [];
  if (model.section === "dreams") return memory.dreams.flatMap(dream => [
    { id: `dream:${dream.id}`, kind: "caption" as const, title: `Dream #${dream.id}${dream.undone ? " · 已撤销" : ""}`, detail: date(dream.at) },
    ...dream.added.map(change => ({ id: `dream:${dream.id}:added:${change.id}`, kind: "change" as const, text: change.text, added: true })),
    ...dream.archived.map(change => ({ id: `dream:${dream.id}:archived:${change.id}`, kind: "change" as const, text: change.text, added: false })),
    ...dream.files.map((file, index) => ({ id: `dream:${dream.id}:file:${index}`, kind: "file" as const,
      text: `写入 ${file.shared ? "共享层" : "本 Bot"} / ${file.name} · v${file.version}` })),
  ]);
  const shared = model.section === "shared";
  const layer = shared ? memory.yours : memory.bot;
  const notes = shared ? memory.files?.yours : memory.files?.bot;
  return [
    ...layer.entries.map(fact => ({ id: `${model.section}:fact:${fact.id}`, kind: "fact" as const, fact })),
    ...(notes ? [{ id: `${model.section}:notes`, kind: "caption" as const, title: "笔记", detail: notes.folder }] : []),
    ...(notes?.files.filter(note => !note.deleted).map(note => ({
      id: `${model.section}:note:${note.name}`, kind: "note" as const, note, shared, cap: memory.files!.cap,
    })) ?? []),
  ];
}

export function MemoryPage(props: { client: FeatureClient }) {
  const revision = signal(0);
  let activeClient = props.client;
  const changed = () => revision.update(value => value + 1);
  let controller = new MemoryController(activeClient, changed);
  const state: State = () => { revision(); return controller; };
  const items = computed(() => rows(state()));
  const tabs = computed(() => [
    { id: "shared", title: "关于你" }, { id: "bot", title: "本 Bot" }, { id: "dreams", title: "Dreams" },
    ...(state().view?.project || state().section === "project" ? [{ id: "project", title: "项目记忆" }] : []),
  ]);
  effect(() => {
    const client = props.client;
    const next = context(client.botId(), client.online(), client.botConfig());
    untracked(() => {
      if (client !== activeClient) {
        controller.dispose();
        activeClient = client;
        controller = new MemoryController(client, changed);
        changed();
      }
      if (controller.observe(next)) void controller.refresh();
    });
  });
  cleanup(() => controller.dispose());
  return <View class="flex-1 min-h-0 min-w-0 bg-background" testID="memory-page">
    <View class="gap-2 px-4 py-3">
      <View class="flex-row flex-wrap items-center justify-between gap-2">
        <View class="flex-row items-center gap-2"><Icon name="memory" size="md" /><Text role="header" class="text-lg font-semibold text-foreground">Memory</Text></View>
        <Button label="刷新 Memory" testID="memory-refresh" disabled={!canRead(state().current) || state().loading}
          busy={state().loading} onPress={() => { void controller.refresh(); }}><Icon name="refresh" /></Button>
      </View>
      <Text class="text-sm text-muted-foreground">查看 Bot 记住的内容。需要更改时，请告诉 Bot。</Text>
    </View>
    <If when={state().current.botId} else={<Empty title="请先选择一个 Bot" description="选择后可查看它的记忆、笔记和整理记录。" />}>
      <If when={state().current.supported} else={<Empty title="此对象没有独立的 Memory" description="群聊或线程请查看所属 Bot；已删除或离线 Bot 暂不可读取。" />}>
        <If when={state().current.online} else={<Empty title="Host 离线" description="连接后重新读取当前 Bot 的 Memory。" />}>
          <Tabs label="Memory 层" value={state().section} items={tabs()} onChange={value => controller.chooseSection(value as Section)} />
          <If when={state().notice}><Text role="summary" class="px-4 py-2 text-sm text-muted-foreground" testID="memory-notice">{state().notice}</Text></If>
          <If when={state().error}><View class="gap-2 p-4"><Text role="alert" class="text-sm text-destructive">{state().error}</Text>
            <Button label="重新读取 Memory" onPress={() => { void controller.refresh(); }} /></View></If>
          <If when={state().loading}><Empty title="正在读取 Memory…" description="正在从 Host 读取当前 Bot 的记忆。" /></If>
          <If when={!state().loading && state().view}>
            <Text class="px-4 py-2 text-xs text-muted-foreground">memoryRev {state().view?.memoryRev} · Host 读取结果</Text>
            <If when={state().selected} else={
              <If when={state().section === "project"} else={
                <List each={items()} keyExtractor={item => item.id} estimatedItemSize={120} class="flex-1 min-h-0" contentClass="gap-3 p-4"
                  testID="memory-list" header={<LayerHeader state={state} />}
                  empty={<Empty title={state().section === "dreams" ? "暂无 Dreams" : "这一层尚无记忆"} />}>
                  {row => <MemoryRow row={row()} state={state} />}
                </List>
              }><ProjectView state={state} /></If>
            }><NoteDetail state={state} /></If>
          </If>
        </If>
      </If>
    </If>
    <InfoDialog state={state} />
    <UnlockDialog state={state} />
  </View>;
}

function LayerHeader(props: { state: State }) {
  const shared = () => props.state().section === "shared";
  const layer = () => shared() ? props.state().view?.yours : props.state().view?.bot;
  const notes = () => shared() ? props.state().view?.files?.yours : props.state().view?.files?.bot;
  const live = () => notes()?.files.filter(note => !note.deleted).length ?? 0;
  return <View class="gap-3 pb-3">
    <If when={props.state().section === "dreams"} else={
      <Card title={shared() ? "关于你的共享记忆" : "这个 Bot 的记忆"}>
        <Text class="text-sm text-muted-foreground">{shared() ? "姓名、时区、重要的人和长期偏好，由你的 Bot 共享。" : "这个 Bot 从与你的聊天中记住的事情。"}</Text>
        <Badge text={`已用 ${layer()?.used ?? 0} / ${layer()?.cap ?? 0} tokens`} />
        <If when={(layer()?.used ?? 0) > (layer()?.cap ?? 0)}><Text class="text-sm text-destructive">这一层超过额度，可请 Bot 整理记忆。</Text></If>
        <If when={shared()} else={<SettingControl state={props.state} field="harnessMemory" />}>
          <SettingControl state={props.state} field="sharedMemory" />
          <Text class="text-xs text-muted-foreground">{props.state().view?.shared ? "本 Bot 正在使用共享记忆。" : "本 Bot 未使用共享记忆；仍可查看共享内容。"}</Text>
        </If>
        <If when={!shared() && (props.state().current.harness !== null || props.state().current.harnessShared)}>
          <Button label="关于 Harness 记忆" variant="ghost" onPress={() => props.state().showInfo("harness")} />
        </If>
        <Text class="text-xs text-muted-foreground">{layer()?.entries.length ?? 0} 条记忆 · {live()} 篇笔记</Text>
        <If when={(layer()?.entries.length ?? 0) === 0 && live() === 0}><Text class="text-sm text-muted-foreground">这一层尚无记忆或笔记。</Text></If>
        <If when={props.state().view?.files} else={<Text class="text-sm text-muted-foreground">此 Host 未提供笔记列表，请升级 Host 后重试。</Text>}>
          <Text class="text-xs text-muted-foreground">笔记 {live()} / {props.state().view?.files?.folderCap} 篇 · 每篇上限 {props.state().view?.files?.cap} tokens</Text>
          <If when={live() > (props.state().view?.files?.folderCap ?? 0)}><Text class="text-sm text-destructive">笔记数量超过额度，可请 Bot 合并整理。</Text></If>
        </If>
      </Card>
    }>
      <Card title="Dreams"><Text class="text-sm text-muted-foreground">Bot 在聊天间隙整理记忆。这里是 Host 提供的最近记录，只读。</Text>
        <Button label="关于 Dreams" variant="ghost" onPress={() => props.state().showInfo("dreams")} /></Card>
    </If>
  </View>;
}

function SettingControl(props: { state: State; field: Setting }) {
  const value = () => settingValue(props.state().current, props.field);
  const label = () => props.field === "sharedMemory" ? "使用共享记忆" : `${harnessName(props.state().current.backend)} 自己的记忆`;
  const submitAction = () => {
    const owner = props.state();
    const intent = owner.intent(props.field);
    return () => { if (intent) void owner.submit(intent); };
  };
  return <View class="gap-2" testID={`memory-setting-${props.field}`}>
    <If when={value() !== null} else={
      <If when={props.field === "harnessMemory" && props.state().current.harnessShared}>
        <Text class="text-sm text-muted-foreground">{label()} · 所有会话共享，不能按 Bot 关闭。</Text>
      </If>
    }>
      <Button label={`${label()}：${value() ? "开启" : "关闭"}`} disabled={props.state().intent(props.field) === null}
        busy={props.state().attempt(props.field)?.outcome === "pending"} onPress={submitAction()} />
    </If>
    <If when={props.state().attempt(props.field)?.outcome === "pending"}><Text class="text-xs text-muted-foreground">等待 Host 确认设置…</Text></If>
    <If when={props.state().attempt(props.field)?.outcome === "unknown"}>
      <Text role="alert" class="text-sm text-destructive">上次设置结果未知，没有自动重发；请先核对 Host 当前值。</Text>
      <Button label="核对并解除防重锁…" variant="ghost" disabled={value() === null}
        onPress={() => props.state().requestUnlock(props.field)} />
    </If>
  </View>;
}

function MemoryRow(props: { row: Row; state: State }) {
  const fact = () => props.row.kind === "fact" ? props.row.fact : null;
  const note = () => props.row.kind === "note" ? props.row.note : null;
  return <View class="gap-2">
    <If when={fact()}>{entry => <Card>
      <Markdown text={entry().text} />
      <Text class="text-xs text-muted-foreground">{author(entry().author, entry().authorBot)} · {date(entry().at)} · {entry().state}</Text>
      <If when={entry().evidence.length > 0}><Text class="text-xs text-muted-foreground">来源消息：{entry().evidence.join("、")}</Text></If>
    </Card>}</If>
    <If when={note()}>{entry => <Card title={entry().name}>
      <If when={entry().description}><Text class="text-sm text-muted-foreground">{entry().description}</Text></If>
      <Text class="text-xs text-muted-foreground">{entry().tokens} tokens · v{entry().version} · {date(entry().at)}</Text>
      <If when={props.row.kind === "note" && props.row.note.tokens > props.row.cap}><Text class="text-sm text-destructive">此笔记超过每篇额度，可请 Bot 整理。</Text></If>
      <Button label={`查看笔记 ${entry().name}`} onPress={() => {
        const row = props.row;
        if (row.kind === "note") void props.state().openNote(row.note, row.shared);
      }} />
    </Card>}</If>
    <If when={props.row.kind === "caption" ? props.row : null}>{row => <View class="gap-1 pt-3">
      <Text role="header" class="text-sm font-semibold text-foreground">{row().title}</Text><Text class="text-xs text-muted-foreground">{row().detail}</Text>
    </View>}</If>
    <If when={props.row.kind === "change" ? props.row : null}>{row => <Card>
      <Badge text={row().added ? "+ 添加" : "− 移除"} /><Markdown text={row().text} />
    </Card>}</If>
    <If when={props.row.kind === "file" ? props.row : null}>{row => <Text class="text-xs text-muted-foreground">{row().text}</Text>}</If>
  </View>;
}

function NoteDetail(props: { state: State }) {
  const version = () => props.state().detail?.versions.find(version => version.id === props.state().selectedVersion);
  const body = () => props.state().selectedVersion === null ? props.state().detail?.content : version()?.content;
  return <Scroll class="flex-1 min-h-0" testID="memory-note-detail"><View class="gap-4 p-4">
    <Button label="返回记忆列表" variant="ghost" onPress={() => props.state().closeFile()} />
    <Text role="header" class="text-base font-semibold text-foreground">{props.state().selected?.name}</Text>
    <Badge text={`${props.state().selected?.shared ? "共享层" : "本 Bot"} · 只读`} />
    <If when={props.state().detailLoading}><Text class="text-sm text-muted-foreground">正在读取笔记及最近版本…</Text></If>
    <If when={props.state().detailError}><Text role="alert" class="text-sm text-destructive">{props.state().detailError}</Text>
      <Button label="重新读取笔记" onPress={() => props.state().retryNote()} /></If>
    <If when={props.state().detail}>
      <Text class="text-xs text-muted-foreground">{props.state().detail?.path}</Text>
      <If when={props.state().detail?.hash}><Text class="text-xs text-muted-foreground">SHA-256 {props.state().detail?.hash}</Text></If>
      <Select label="笔记版本" value={props.state().selectedVersion === null ? "current" : String(props.state().selectedVersion)}
        items={[{ value: "current", title: "当前内容" }, ...(props.state().detail?.versions.map(version => ({ value: String(version.id), title: `v${version.id} · ${date(version.at)}` })) ?? [])]}
        onChange={value => { if (value !== null) props.state().chooseVersion(value === "current" ? null : Number(value)); }} />
      <Text class="text-xs text-muted-foreground">最近 {props.state().detail?.versions.length} 个版本（Host 最多返回 20 个）</Text>
      <If when={version()}>{value => <Text class="text-xs text-muted-foreground">v{value().id} · {date(value().at)} · {author(value().author, value().authorBot)} · {value().cause} · rev {value().rev}</Text>}</If>
      <If when={body() !== null} else={<Text class="text-sm text-muted-foreground">此版本记录了笔记删除。</Text>}>
        <If when={body()?.length} else={<Text class="text-sm text-muted-foreground">此版本的内容为空。</Text>}><Markdown text={body() ?? ""} /></If>
      </If>
    </If>
  </View></Scroll>;
}

function ProjectView(props: { state: State }) {
  return <Scroll class="flex-1 min-h-0" testID="memory-project"><View class="gap-3 p-4">
    <Card title="项目记忆"><Badge text={`${harnessName(props.state().current.backend)} · 只读`} />
      <Text class="text-xs text-muted-foreground">{props.state().view?.project?.path}</Text>
      <If when={props.state().view?.project?.text} else={<Text class="text-sm text-muted-foreground">尚未保存项目记忆。</Text>}>
        <Markdown text={props.state().view?.project?.text ?? ""} />
      </If>
    </Card>
  </View></Scroll>;
}

function InfoDialog(props: { state: State }) {
  const points = () => props.state().info === "dreams" ? dreamsInfo : harnessInfo(harnessName(props.state().current.backend),
    props.state().current.harnessShared ? "shared" : props.state().current.backend === "claude" ? "readable" : "hidden");
  return <Dialog title={props.state().info === "dreams" ? "Dreams 如何整理记忆" : "关于 Harness 记忆"}
    open={props.state().info !== null} onOpenChange={open => { if (!open) props.state().showInfo(null); }}
    footer={<Button label="关闭说明" onPress={() => props.state().showInfo(null)} />}>
    <Scroll class="max-h-96"><View class="gap-4">
      <Each of={points()} key={point => point.title}>{point => <Card title={point().title}><Text class="text-sm text-muted-foreground">{point().detail}</Text></Card>}</Each>
    </View></Scroll>
  </Dialog>;
}

function UnlockDialog(props: { state: State }) {
  const field = () => props.state().unlock?.attempt.intent.field ?? "sharedMemory";
  return <Dialog title="核对 Memory 设置" open={props.state().unlock !== null}
    onOpenChange={open => { if (!open) props.state().cancelUnlock(); }}
    footer={<View class="flex-row flex-wrap gap-2"><Button label="保留防重锁" onPress={() => props.state().cancelUnlock()} />
      <Button label="我已核对，解除本机锁" onPress={() => props.state().confirmUnlock()} /></View>}>
    <Text class="text-sm text-foreground">请先在 Bot 设置核对 Host 当前值。此操作只清除本机防重锁，不证明原请求成功，也不会重发或修改 Host。</Text>
    <Text class="text-sm text-muted-foreground">Bot：{props.state().current.botId} · {field()}：{settingValue(props.state().current, field()) === true ? "开启" : settingValue(props.state().current, field()) === false ? "关闭" : "能力未知"}</Text>
  </Dialog>;
}

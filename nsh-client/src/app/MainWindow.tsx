import type { JSX } from "nsh";
import { cleanup, computed, keymap, List, signal, Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import type { AppPreferences } from "./preferences";
import type { AppPage, AppStore } from "./store";
import { array, object, string, type JsonObject } from "../features/contracts";
import { BotEditor } from "../features/bots/BotEditor";
import { MemoryPage } from "../features/memory/MemoryPage";
import { RoutinesPage } from "../features/routines/RoutinesPage";
import { WorkflowsPage } from "../features/workflows/WorkflowsPage";
import { WorkflowPins } from "../features/workflows/WorkflowPins";
import { ExtensionsPage } from "../features/extensions/ExtensionsPage";
import { ComputersPage } from "../features/settings/ComputersPage";
import { NetworkPage } from "../features/settings/NetworkPage";
import { SettingsPage } from "../features/settings/SettingsPage";
import { UsagePage } from "../features/settings/UsagePage";
import { Button } from "../ui/Button";
import { Empty } from "../ui/Content";
import { Field } from "../ui/Field";
import { Icon, type IconName } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import { RemotePage } from "../features/remote/RemotePage";
import type { RemoteAppRuntime } from "./remote";
import { CreateThread, ThreadActions } from "../features/chat/ThreadTools";
import { createArchive } from "./archive";
import { ThreadList } from "../features/chat/ThreadList";
import { createBotVisibility, rosterIncomplete, visibilityEligible } from "./bot-visibility";
import { createRead } from "../features/requests";
import { collectThreads, threadsPartial } from "../features/chat/thread-list";
import { SearchPalette } from "../features/search/SearchPalette";
import type { SearchPaletteItem } from "../features/search/model";

const navigation: { id: AppPage; label: string; icon: IconName }[] = [
  { id: "bots", label: "Bots", icon: "chat" }, { id: "threads", label: "Threads", icon: "threads" },
  { id: "workflows", label: "Workflows", icon: "workflow" }, { id: "computers", label: "Computers", icon: "computer" },
  { id: "network", label: "Network", icon: "network" }, { id: "extensions", label: "Extensions", icon: "extension" },
  { id: "usage", label: "Usage", icon: "usage" },
];
type RosterRow = { key: string; section: string; bot: JsonObject | null };

export function MainWindow(props: { store: AppStore; preferences: AppPreferences; chat?: () => JSX.Element; library?: () => JSX.Element; remote?: RemoteAppRuntime; speech?: () => JSX.Element }) {
  const page = props.store.page;
  const searchOpen = signal(false);
  const search = signal("");
  const workflowFocus = signal<string | null>(null);
  const filter = signal("all");
  const folded = signal<string[]>([]);
  const edit = signal<{ key: number; bot: JsonObject | null; group: boolean } | null>(null);
  const editorSequence = signal(0);
  const newThread = signal<{ key: number; botId: string } | null>(null);
  const archive = createArchive(props.store, () => page() === "threads");
  const threadComputerContext = computed(() => JSON.stringify([props.store.state().sessionId, props.store.generation(), page() === "threads"]));
  const threadComputer = createRead(props.store.feature, "hello", () => {
    threadComputerContext();
    return page() === "threads" ? {} : null;
  });
  const paletteWorkflows = createRead(props.store.feature, "workflows", () => searchOpen() && page() === "workflows" ? {} : null);
  const computerName = () => threadComputer.loading() || threadComputer.error() ? null : string(object(threadComputer.value()).name) || null;
  const partialThreads = () => rosterIncomplete(props.store.snapshot()) || threadsPartial(props.store.bots(), archive.rows(), props.store.snapshot().truncated);
  const closeSearch = () => searchOpen.set(false);
  const openSearch = () => searchOpen.set(true);
  cleanup(keymap.bind("mod+k", openSearch));
  const searchKind = () => page() === "threads" ? "threads" : page() === "workflows" ? "workflows" : "bots";
  const searchItems = (): SearchPaletteItem[] => {
    if (searchKind() === "workflows") return array(object(paletteWorkflows.value()).workflows).map(object)
      .filter(row => string(row.id) && string(row.title)).map(row => ({ key: `workflow:${string(row.id)}`, title: string(row.title),
        subtitle: "工作流", words: [string(row.title)], pick: () => { workflowFocus.set(string(row.id)); page.set("workflows"); } }));
    if (searchKind() === "threads") return collectThreads(props.store.bots(), archive.rows())
      .filter(row => string(row.task.thread)).sort((left, right) => Number(right.task.createdAt ?? 0) - Number(left.task.createdAt ?? 0))
      .map(row => ({ key: `thread:${string(row.owner.id)}:${string(row.task.id)}`, title: string(row.task.title, "未命名工作"),
        subtitle: string(row.owner.name), words: [string(row.task.title), string(row.owner.name)],
        pick: () => { page.set("threads"); void props.store.openThread({ botId: string(row.owner.id), taskId: string(row.task.id), threadId: string(row.task.thread) }); } }));
    return props.store.bots().filter(row => {
      const config = object(row.config);
      return string(row.id) && config.deleted !== true && config.hidden !== true
        && (filter() === "archived" ? config.archived === true : config.archived !== true)
        && (filter() !== "pinned" || config.pinned === true) && (filter() !== "unread" || Number(row.unread) > 0);
    }).map(row => {
      const config = object(row.config);
      const title = string(row.name, "未命名 Bot");
      const description = string(config.description);
      const backend = string(row.backend);
      const activity = string(row.activity);
      return { key: `bot:${string(row.id)}`, title, subtitle: description || backend,
        words: [title, description, backend, activity, string(row.lastMessage)], pick: () => { page.set("bots"); void props.store.select(string(row.id)); } };
    });
  };
  const searchLabel = () => searchKind() === "bots" ? "搜索 Bot" : searchKind() === "threads" ? "搜索线程" : "搜索工作流";
  const searchPartial = () => searchKind() === "threads" ? partialThreads()
    : searchKind() === "bots" ? rosterIncomplete(props.store.snapshot()) : object(paletteWorkflows.value()).truncated === true;
  const searchHint = () => searchKind() === "bots" ? "没有匹配的 Bot" : searchKind() === "threads" ? "没有匹配的线程" : "没有匹配的工作流";
  const visibility = createBotVisibility(props.store);
  cleanup(visibility.close);
  const hideBot = (id: string) => visibility.change(id, true, async name => {
    const answer = await AlertDialog.show({ title: `从侧栏隐藏“${name}”？`, description: "操作前会选中对应 Bot。不会删除 Bot 或聊天记录，可在 Settings 的已隐藏 Bot 区域恢复。", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "hide", label: "隐藏", role: "default" }] });
    return answer.action === "hide";
  });
  const fullBot = (row: JsonObject) => ({ ...object(row.config), id: row.id ?? null, name: row.name ?? null, backend: row.backend ?? null });
  const choose = (id: string) => { if (props.store.selectionAction()) return; page.set("bots"); void props.store.select(id); };
  const openEditor = (bot: JsonObject | null, group = false) => { editorSequence.update(value => value + 1); edit.set({ key: editorSequence(), bot, group }); };
  const rows = computed<RosterRow[]>(() => {
    const query = search().trim().toLowerCase();
    const bots = props.store.bots().filter(bot => {
      const config = object(bot.config);
      return config.deleted !== true && config.hidden !== true && (filter() === "archived" ? config.archived === true : config.archived !== true)
        && (filter() !== "pinned" || config.pinned === true) && (filter() !== "unread" || Number(bot.unread) > 0)
        && `${string(bot.name)} ${string(bot.backend)}`.toLowerCase().includes(query);
    });
    const sections = new Map<string, JsonObject[]>();
    for (const bot of bots) {
      const config = object(bot.config);
      const group = config.pinned === true ? "置顶" : props.preferences.value().groupBots ? string(config.section, "Bots") || "Bots" : "Bots";
      sections.set(group, [...(sections.get(group) ?? []), bot]);
    }
    return [...sections].sort(([left], [right]) => left === "置顶" ? -1 : right === "置顶" ? 1 : left.localeCompare(right)).flatMap(([section, entries]) => [
      { key: `section:${section}`, section, bot: null }, ...folded().includes(section) ? [] : entries.map(bot => ({ key: `bot:${string(bot.id)}`, section, bot })),
    ]);
  });
  const removeBot = async () => {
    const selected = props.store.botId(); if (!selected) return;
    const answer = await AlertDialog.show({ title: `删除“${string(props.store.bot().name)}”？`, description: "删除 Bot 及其工作。此操作无法从本客户端撤销。", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "delete", label: "删除 Bot", role: "destructive" }] });
    if (answer.action !== "delete" || props.store.botId() !== selected) return;
    const result = await props.store.feature.mutate("deleteBot", { botId: selected }, "删除 Bot"); props.store.notify(result.message);
  };
  const botMenu = () => [
    { label: "Bot 设置…", disabled: !props.store.botId(), onSelect: () => openEditor(props.store.feature.botConfig()) },
    { label: "Memory", disabled: !props.store.botId(), onSelect: () => page.set("memory") },
    { label: "Library", disabled: !props.store.botId(), onSelect: () => page.set("library") },
    { label: "Routines", disabled: !props.store.botId(), onSelect: () => page.set("routines") },
    { label: "删除 Bot…", disabled: !props.store.botId() || !props.store.online(), onSelect: () => void removeBot() },
  ];
  return <View class="flex-1 min-h-0 min-w-0 flex-row bg-background" testID="codync-shell">
    <View class="w-16 items-center gap-2 border-r border-border bg-card pb-3 pt-14">
      <Each of={navigation}>{item => <Button label={item().label} iconOnly testID={`nav-${item().id}`} variant="ghost" selected={page() === item().id} onPress={() => { page.set(item().id); search.set(""); }}><Icon name={item().icon} size="md" /></Button>}</Each>
      <View class="flex-1" />
      <Button label="搜索" iconOnly variant="ghost" testID="open-search-palette" onPress={openSearch}><Icon name="search" size="md" /></Button>
      <Button label="Settings" iconOnly testID="nav-settings" variant="ghost" selected={page() === "settings"} onPress={() => page.set("settings")}><Icon name="settings" size="md" /></Button>
    </View>
    <If when={page() === "bots" || page() === "threads"}>
      <View class="w-64 min-h-0 border-r border-border bg-card" testID="roster">
        <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-2 px-4"><Text role="header" class="flex-1 text-base font-semibold text-foreground">{page() === "threads" ? "Threads" : "Bots"}</Text>
          <Menu label="新建" icon="plus" items={[{ label: "新建 Bot…", disabled: !props.store.online(), onSelect: () => openEditor(null) }, { label: "新建群聊…", disabled: !props.store.online(), onSelect: () => openEditor(null, true) }, { label: "新建工作线程…", disabled: !props.store.online() || !props.store.botId(), onSelect: () => { editorSequence.update(value => value + 1); newThread.set({ key: editorSequence(), botId: props.store.botId()! }); } }]} />
          <If when={page() === "bots"}><Menu label="筛选" icon="more" items={[{ label: "全部", onSelect: () => filter.set("all") }, { label: "未读", onSelect: () => filter.set("unread") }, { label: "置顶", onSelect: () => filter.set("pinned") }, { label: "已归档", onSelect: () => filter.set("archived") }]} /></If>
        </View>
        <View class="px-3 pb-3"><Field label={page() === "threads" ? "搜索线程" : "搜索 Bot"} value={search()} onChange={search.set} testID="roster-search" /></View>
        <If when={page() === "bots"}>
          <WorkflowPins client={props.store.feature} onOpen={id => { workflowFocus.set(id); page.set("workflows"); }} />
          <List each={rows()} keyExtractor={row => row.key} class="flex-1 min-h-0" estimatedItemSize={64} empty={<Empty title={props.store.online() ? "没有匹配的 Bot" : "尚未连接"} description={props.store.online() ? "从右上角新建 Bot。" : "前往 Computers 连接本机 Host。"} />}>
            {row => <If when={row().bot} else={<Button label={row().section} variant="ghost" selected={!folded().includes(row().section)} onPress={() => folded.update(current => current.includes(row().section) ? current.filter(section => section !== row().section) : [...current, row().section])}><Icon name={folded().includes(row().section) ? "folder" : "down"} /></Button>}>
              <View class="px-2 py-0.5"><View class="flex-row items-center"><View class="min-w-0 flex-1"><Button label={props.store.selectionAction() === row().bot?.id ? "正在切换…" : string(row().bot?.name)} variant="ghost" busy={props.store.selectionAction() === row().bot?.id} disabled={!!props.store.selectionAction() || props.store.threadOpenState()?.pending === true || visibility.pending() !== null} selected={props.store.botId() === row().bot?.id} onPress={() => choose(string(row().bot?.id))} testID={`bot-${string(row().bot?.id)}`} /></View>
                <If when={!rosterIncomplete(props.store.snapshot()) && visibilityEligible(row().bot ?? undefined, true)}><Menu label={`Bot 显示操作 ${string(row().bot?.name)}`} icon="more" items={[{ label: "从侧栏隐藏…", disabled: !visibility.canChange(string(row().bot?.id), true), onSelect: () => { void hideBot(string(row().bot?.id)); } }]} /></If>
              </View><View class="flex-row gap-2 px-3 pb-2"><Text class="flex-1 truncate text-xs text-muted-foreground">{string(row().bot?.activity) || string(row().bot?.status)}</Text><If when={Number(row().bot?.unread) > 0}><Text class="text-xs text-primary">{String(row().bot?.unread)}</Text></If></View></View>
            </If>}
          </List>
        </If>
        <If when={page() === "threads"}><ThreadList bots={props.store.bots()} older={archive.rows()} query={search()} preferences={props.preferences} opening={props.store.threadOpenState()?.pending === true}
          partial={partialThreads()} computerName={computerName()}
          selected={{ botId: string(object(props.store.snapshot().selectedThread).botId), taskId: string(object(props.store.snapshot().selectedThread).taskId) }}
          onOpen={row => { void props.store.openThread({ botId: string(row.owner.id), taskId: string(row.task.id), threadId: string(row.task.thread) }); }}
          actions={row => <ThreadActions store={props.store} botId={string(row.owner.id)} task={row.task} />} /></If>
        <If when={page() === "threads"}><View class="gap-1 border-t border-border px-3 py-2">
          <If when={props.preferences.value().threadGrouping === "computer" || !!threadComputer.error()}>
            <Text class="text-xs text-muted-foreground">电脑名称来自最近读取；更名后可刷新名称。</Text>
            <If when={threadComputer.error()}><Text role="alert" class="text-xs text-destructive">{threadComputer.error()}</Text></If>
            <Button label={threadComputer.loading() ? "正在读取电脑名称…" : "刷新电脑名称"} disabled={!props.store.online() || threadComputer.loading()} onPress={() => { void threadComputer.refresh(); }} />
          </If>
          <If when={archive.error()}><Text role="alert" class="text-xs text-destructive">{archive.error()}</Text></If><Button label={archive.loading() ? "正在读取历史线程…" : archive.error() ? "刷新历史线程" : archive.more() ? "更早的线程" : partialThreads() ? "历史页已读完；列表仍不完整" : "已显示全部历史线程"} disabled={!props.store.online() || archive.loading() || !archive.more() && !archive.error()} onPress={() => { if (archive.error()) archive.refresh(); else void archive.load(); }} />
        </View></If>
        <View class="gap-1 border-t border-border p-3"><Text class="line-clamp-2 text-xs text-muted-foreground">{props.store.online() ? "Host 已连接" : string(props.store.snapshot().hostStatus, "Host 未连接")}</Text>
          <If when={props.store.fault()}><Text role="alert" class="text-xs text-destructive">{props.store.fault()}</Text></If>
          <Button label={props.store.connectionAction() ? props.store.connectionAction() === "connect" ? "正在连接…" : "正在刷新…" : props.store.state().connected === true ? "刷新" : "连接本机 Host"} variant="ghost" busy={!!props.store.connectionAction()} disabled={!!props.store.connectionAction()} onPress={() => { if (props.store.state().connected === true) void props.store.refresh(); else void props.store.connect(); }} /></View>
      </View>
    </If>
    <View class="flex-1 min-h-0 min-w-0">
      <If when={page() === "bots" || page() === "threads"}>
        <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-3 border-b border-border px-5"><Text class="flex-1 text-base font-semibold text-foreground">{string(props.store.bot().name, "Codync")}</Text><If when={props.store.botId()}>{props.speech?.()}<Menu label="Bot 操作" icon="more" items={botMenu()} /></If></View>
        <If when={props.store.threadOpenState()?.pending}><Text role="summary" class="border-b border-border px-4 py-2 text-xs text-muted-foreground">正在打开工作线程…</Text></If>
        <If when={props.store.threadOpenState()?.error}><View role="alert" class="flex-row flex-wrap items-center gap-2 border-b border-border px-4 py-2"><Text class="min-w-0 flex-1 text-sm text-destructive">{props.store.threadOpenState()?.error}</Text><Button label="重试打开此线程" disabled={props.store.threadOpenState()?.pending} onPress={() => { void props.store.retryThreadOpen(); }} /></View></If>
        <If when={props.store.botId()} else={<Empty title={props.store.online() ? "选择一个 Bot" : "连接你的电脑"} description="与你的 Agent 聊天，查看工作与共享文件。"><Button label="Computers" onPress={() => page.set("computers")} /></Empty>}>
          {props.chat ? props.chat() : <Empty title="聊天视图正在迁移" />}
        </If>
      </If>
      <If when={page() === "workflows"}><WorkflowsPage client={props.store.feature} initialWorkflowId={workflowFocus()} /></If>
      <If when={page() === "computers"}><ComputersPage store={props.store} /></If>
      <If when={page() === "remote"}><View class="flex-row items-center border-b border-border p-3"><Button label="返回 Computers" variant="ghost" onPress={() => page.set("computers")} /></View>{props.remote ? <RemotePage client={props.remote.client} status={props.remote.status} activationError={props.remote.error()} onActivate={() => { void props.remote?.activate(); }} /> : <Empty title="远程服务未配置" description="没有远程会话实例；未启动账户服务。" />}</If>
      <If when={page() === "network"}><NetworkPage client={props.store.feature} /></If>
      <If when={page() === "extensions"}><ExtensionsPage client={props.store.feature} /></If>
      <If when={page() === "usage"}><UsagePage client={props.store.feature} language={props.preferences.value().language} /></If>
      <If when={page() === "settings"}><SettingsPage store={props.store} preferences={props.preferences} /></If>
      <If when={page() === "memory" || page() === "library" || page() === "routines"}><View class="flex-row items-center gap-3 border-b border-border px-4 py-2"><Button label="返回聊天" variant="ghost" onPress={() => page.set("bots")} /><Text class="text-sm text-muted-foreground">{string(props.store.bot().name)}</Text></View></If>
      <If when={page() === "memory"}><MemoryPage client={props.store.feature} /></If>
      <If when={page() === "routines"}><RoutinesPage client={props.store.feature} language={props.preferences.value().language} /></If>
      <If when={page() === "library"}>{props.library ? props.library() : <Empty title="Library 尚未接入" />}</If>
      <If when={props.store.notice()}><View class="border-t border-border bg-card px-4 py-2"><Text role="summary" class="line-clamp-3 text-sm text-muted-foreground">{props.store.notice()}</Text></View></If>
      <Each of={props.store.mutationReceipts().filter(receipt => receipt.outcome === "unknown")}>{receipt => <View class="border-t border-border px-4 py-2"><Text role="alert" class="text-xs text-destructive">{`${receipt().method ?? "操作"} · 原请求 ${receipt().id} 结果未确认；该目标继续锁定，没有自动重发。`}</Text></View>}</Each>
    </View>
    <Each of={edit() ? [edit()!] : []} key={editor => editor.key}>{editor => <BotEditor client={props.store.feature} bot={editor().bot} group={editor().group} bots={props.store.bots().map(fullBot)} onClose={() => edit.set(null)} />}</Each>
    <Each of={newThread() ? [newThread()!] : []} key={request => request.key}>{request => <CreateThread store={props.store} botId={request().botId} onClose={() => newThread.set(null)} />}</Each>
    <If when={searchOpen()}><SearchPalette items={searchItems()} label={searchLabel()} empty={searchHint()} partial={searchPartial()} onClose={closeSearch} /></If>
  </View>;
}

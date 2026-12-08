import { computed, effect, List, signal, Text, View, type JSX } from "nsh";
import { Button as BaseButton } from "nsh/base";
import type { AppPreferences } from "../../app/preferences";
import { string, type JsonObject } from "../contracts";
import { Button } from "../../ui/Button";
import { Empty } from "../../ui/Content";
import { Menu } from "../../ui/Menu";
import { collectThreads, threadSections, threadStatus, type ThreadFilter, type ThreadGrouping, type ThreadOrder, type ThreadRow } from "./thread-list";

type ListItem = { key: string; section: string; title: string; count: number; row: ThreadRow | null };

export function ThreadList(props: {
  bots: JsonObject[];
  older: JsonObject[];
  query: string;
  preferences: AppPreferences;
  opening?: boolean;
  selected?: { botId: string; taskId: string };
  onOpen: (row: ThreadRow) => void;
  actions?: (row: ThreadRow) => JSX.Element;
}) {
  const filter = signal<ThreadFilter>(props.preferences.value().threadFilter);
  const grouping = signal<ThreadGrouping>(props.preferences.value().threadGrouping);
  const order = signal<ThreadOrder>(props.preferences.value().threadOrder);
  const folded = signal<string[]>(props.preferences.value().foldedThreadSections);
  effect(() => {
    const preferences = props.preferences.value();
    filter.set(preferences.threadFilter);
    grouping.set(preferences.threadGrouping);
    order.set(preferences.threadOrder);
    folded.set(preferences.foldedThreadSections);
  });
  const rows = computed(() => collectThreads(props.bots, props.older));
  const sections = computed(() => threadSections(rows(), { query: props.query, filter: filter(), grouping: grouping(), order: order() }));
  const items = computed<ListItem[]>(() => sections().flatMap(section => [
    { key: `section:${section.key}`, section: section.key, title: section.title, count: section.rows.length, row: null },
    ...folded().includes(section.key) ? [] : section.rows.map(row => ({ key: row.key, section: section.key, title: section.title, count: 0, row })),
  ]));
  const labels: Record<ThreadFilter, string> = { all: "全部", active: "进行中", needsYou: "需处理", ended: "已结束" };
  const toggle = (key: string) => {
    const next = folded().includes(key) ? folded().filter(value => value !== key) : [...folded(), key];
    folded.set(next);
    props.preferences.update({ foldedThreadSections: next });
  };
  const updateFilter = (next: ThreadFilter) => { filter.set(next); props.preferences.update({ threadFilter: next }); };
  const updateGrouping = (next: ThreadGrouping) => { grouping.set(next); props.preferences.update({ threadGrouping: next }); };
  const updateOrder = (next: ThreadOrder) => { order.set(next); props.preferences.update({ threadOrder: next }); };
  return <View class="flex-1 min-h-0" testID="thread-list">
    <View class="flex-row items-center justify-between border-b border-border px-2 pb-2">
      <Menu label={`状态：${labels[filter()]}`} items={[
        { label: "所有工作", onSelect: () => updateFilter("all") }, { label: "进行中的工作", onSelect: () => updateFilter("active") },
        { label: "需要我处理的工作", onSelect: () => updateFilter("needsYou") }, { label: "已结束的工作", onSelect: () => updateFilter("ended") },
      ]} />
      <Menu label={grouping() === "bot" ? "按 Bot" : "不分组"} items={[
        { label: "按 Bot 分组", onSelect: () => updateGrouping("bot") }, { label: "不分组", onSelect: () => updateGrouping("none") },
      ]} />
      <Menu label={order() === "status" ? "状态优先" : "新近创建"} items={[
        { label: "状态优先", onSelect: () => updateOrder("status") }, { label: "按创建时间", onSelect: () => updateOrder("created") },
      ]} />
    </View>
    <Text role="summary" testID="thread-count" class="px-3 py-2 text-xs text-muted-foreground">{`${sections().reduce((count, section) => count + section.rows.length, 0)} 项工作`}</Text>
    <List each={items()} keyExtractor={item => item.key} class="flex-1 min-h-0" estimatedItemSize={72}
      empty={<Empty title="没有匹配的工作" description="可调整状态筛选，或清空搜索。" />}>
      {item => <If when={item().row} else={<View class="px-2 py-1"><Button label={`${item().title} · ${item().count}`} testID={`thread-section-${item().section}`} variant="ghost" selected={!folded().includes(item().section)} onPress={() => toggle(item().section)} /></View>}>
        <Each of={item().row ? [item().row!] : []} key={row => row.key}>{row => <View class="gap-1 px-2 py-1.5" testID={`thread-row-${string(row().owner.id)}-${string(row().task.id)}`}>
          <View class="flex-row items-center"><BaseButton accessibilityLabel={string(row().task.title, "未命名工作")}
            class="min-h-8 min-w-0 flex-1 flex-row items-center rounded-md px-3 py-1.5 hover:bg-muted active:bg-accent selected:bg-accent disabled:opacity-40 focus-visible:ring-2 focus-visible:ring-ring"
            testID={`thread-open-${string(row().owner.id)}-${string(row().task.id)}`} disabled={!string(row().task.thread) || props.opening === true}
            selected={props.selected?.botId === row().owner.id && props.selected?.taskId === row().task.id} onPress={() => { if (string(row().task.thread)) props.onOpen(row()); }}>
            <Text class="min-w-0 flex-1 truncate text-sm text-foreground">{string(row().task.title, "未命名工作")}</Text>
          </BaseButton><View class="shrink-0">{props.actions?.(row())}</View></View>
          <Text class="truncate px-3 text-xs text-muted-foreground">{`${string(row().owner.name)} · ${threadStatus(row().task)}`}</Text>
          <If when={!string(row().task.thread)}><Text class="px-3 text-xs text-muted-foreground">尚无可打开的线程</Text></If>
        </View>}</Each>
      </If>}
    </List>
  </View>;
}

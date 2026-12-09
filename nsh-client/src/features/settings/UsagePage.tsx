import { cleanup, computed, effect, keymap, List, localeSettings, signal, Text, View, type ViewRef } from "nsh";
import { array, number, object, string, type FeatureClient, type JsonObject } from "../contracts";
import { createMutation, createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Switch } from "../../ui/Switch";
import { createUsageProviderList, usageHasNoReading, usageOutOfDate, usageResetLine, usageWindowTitle } from "./usage-model";

export function UsagePage(props: { client: FeatureClient; language: "zh" | "en" }) {
  const usage = createRead(props.client, "usage", () => ({ refresh: true }));
  const mutation = createMutation(props.client, usage.refresh);
  const providerList = createUsageProviderList();
  const providers = computed(() => providerList(usage.value()));
  const services = () => array(object(usage.value()).services).map(object);
  const rowRefs = new Map<string, ViewRef>();
  const gripRefs = new Map<string, ViewRef>();
  const dragOrder = signal<string[] | null>(null);
  const held = signal<string | null>(null);
  const orderedServices = computed(() => {
    const rows = services();
    const order = dragOrder();
    if (!order) return rows;
    const byId = new Map(rows.map(row => [string(row.id), row]));
    return [...order.flatMap(id => byId.has(id) ? [byId.get(id)!] : []), ...rows.filter(row => !order.includes(string(row.id)))];
  });
  let moving: string[] = [];
  let dragStartOrder: string[] = [];
  let moveTicket = 0;
  let pendingMove = Promise.resolve();
  const cancelDrag = () => { moveTicket++; held.set(null); dragOrder.set(null); moving = []; dragStartOrder = []; pendingMove = Promise.resolve(); };
  effect(() => {
    if (!held()) return;
    const unbind = keymap.bind("escape", cancelDrag);
    cleanup(unbind);
  });
  const updateDragOver = async (id: string, pageY: number) => {
    const ticket = ++moveTicket;
    const refs = [...rowRefs.entries()];
    const measurements = await Promise.all(refs.map(async ([rowId, ref]) => [rowId, await ref.measure()] as const));
    if (ticket !== moveTicket || !held() || !moving.includes(id)) return;
    for (const [target, measurement] of measurements) {
      if (!measurement || target === id) continue;
      const { y } = measurement.pagePosition;
      const height = measurement.bounds.size.height;
      if (pageY < y || pageY > y + height) continue;
      const down = moving.indexOf(target) > moving.indexOf(id);
      if (down ? pageY <= y + height / 2 : pageY >= y + height / 2) continue;
      const from = moving.indexOf(id);
      const to = moving.indexOf(target);
      if (from < 0 || to < 0) continue;
      moving = [...moving];
      moving.splice(from, 1);
      moving.splice(to, 0, id);
      dragOrder.set(moving);
      return;
    }
  };
  const finishDrag = async () => {
    await pendingMove;
    const next = moving;
    const changed = next.join() !== dragStartOrder.join();
    held.set(null);
    moving = [];
    dragStartOrder = [];
    if (!changed) { dragOrder.set(null); return; }
    void mutation.run("setUsageOrder", { ids: next }, "调整用量顺序").finally(() => dragOrder.set(null));
  };
  const reorder = (id: string, offset: number) => {
    if (mutation.blocked()) return;
    const order = services().map(service => string(service.id));
    const index = order.indexOf(id);
    const destination = index + offset;
    if (index < 0 || destination < 0 || destination >= order.length) return;
    [order[index], order[destination]] = [order[destination], order[index]];
    void mutation.run("setUsageOrder", { ids: order }, "调整用量顺序");
  };
  return <View class="flex-1 min-w-0">
    <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-3 border-b border-border px-5"><Text role="header" class="flex-1 text-base font-semibold text-foreground">Usage</Text><Button label="刷新用量" disabled={usage.loading() || !props.client.online()} onPress={() => void usage.refresh()} /></View>
    <If when={usage.error() || mutation.error()}><Text role="alert" class="px-5 py-3 text-sm text-destructive">{usage.error() || mutation.error()}</Text></If>
    <List each={providers()} keyExtractor={row => string(row.id)} estimatedItemSize={180} class="flex-1" contentClass="gap-4 p-5"
      empty={<Empty title={usage.loading() ? "正在读取用量…" : props.client.online() ? "暂无用量信息" : "Host 未连接"} />}>
      {provider => <Card title={string(object(provider()).name)}><If when={array(object(provider()).loginProfiles).length}><Text class="text-sm font-semibold text-foreground">{string(object(provider()).defaultLoginProfile, "默认身份")}</Text></If><UsageWindows login={object(provider())} language={props.language} />
        <Each of={array(object(provider()).loginProfiles)}>{login => <View class="gap-2"><Text class="text-sm font-semibold text-foreground">{string(object(login()).name, "默认身份")}</Text><UsageWindows login={object(login())} language={props.language} /></View>}</Each>
      </Card>}
    </List>
    <If when={services().length}><View class="max-h-48 border-t border-border p-3"><Text class="text-sm font-semibold text-foreground">显示与顺序</Text><List each={orderedServices()} keyExtractor={row => string(row.id)} estimatedItemSize={40}>
      {service => <View ref={ref => { rowRefs.set(string(service().id), ref); }} class={`flex-row items-center gap-2 ${held() === string(service().id) ? "opacity-50" : ""}`}>
        <View ref={ref => { gripRefs.set(string(service().id), ref); }} role="button" focusable accessibilityLabel={`移动 ${string(service().name, string(service().id))}`} class="min-h-8 min-w-8 items-center justify-center rounded hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring" onBlur={cancelDrag} onKeyDown={event => { if (event.key === "ArrowUp") reorder(string(service().id), -1); else if (event.key === "ArrowDown") reorder(string(service().id), 1); }}
          onStartShouldSetResponder={() => false} onMoveShouldSetResponder={(_, gesture) => !mutation.blocked() && gesture.numberActiveTouches === 1 && Math.hypot(gesture.dx, gesture.dy) >= 4}
          onResponderGrant={() => { const ids = services().map(row => string(row.id)); moving = ids; dragStartOrder = ids; pendingMove = Promise.resolve(); dragOrder.set(ids); held.set(string(service().id)); gripRefs.get(string(service().id))?.focus(); return true; }}
          onResponderMove={event => { pendingMove = updateDragOver(string(service().id), event.pageY); }} onResponderRelease={finishDrag} onResponderTerminate={cancelDrag} onResponderTerminationRequest={() => false}>
          <Text class="text-muted-foreground">⠿</Text>
        </View>
        <Switch label={string(service().name, string(service().id))} checked={service().shown !== false} disabled={mutation.blocked()} onChange={shown => void mutation.run("setUsageShown", { id: service().id ?? null, shown }, "更新用量显示")} /><If when={usageHasNoReading(service(), object(usage.value()))}><Text class="text-xs text-muted-foreground">尚无读数</Text></If><View class="flex-1" /><Button label="上移" disabled={mutation.blocked()} onPress={() => reorder(string(service().id), -1)} /><Button label="下移" disabled={mutation.blocked()} onPress={() => reorder(string(service().id), 1)} /></View>}
    </List></View></If>
  </View>;
}

function UsageWindows(props: { login: JsonObject; language: "zh" | "en" }) {
  return <View class="gap-3"><Each of={array(props.login.windows)}>{item => <View class="gap-1.5">
    <View class="flex-row gap-2"><Text class="flex-1 text-sm text-foreground">{usageWindowTitle(object(item()))}</Text><Text class="text-sm text-muted-foreground">{string(object(item()).text) || `${Math.round(number(object(item()).percent))}%`}</Text></View>
    <If when={!object(item()).text && usageResetLine(object(item()), props.language, localeSettings().timeZone)}><Text class="text-xs text-muted-foreground">{usageResetLine(object(item()), props.language, localeSettings().timeZone)}</Text></If>
    <If when={!object(item()).text}><View class="h-1.5 overflow-hidden rounded-sm bg-secondary"><View style={{ width: `${Math.max(0, Math.min(100, number(object(item()).percent)))}%` }} class="h-1.5 bg-primary" /></View></If>
  </View>}</Each><If when={!array(props.login.windows).length}><Text class="text-sm text-muted-foreground">尚无用量读数</Text></If><If when={usageOutOfDate(props.login)}><Text class="text-sm text-muted-foreground">上次读取失败，已保留最近读数。</Text></If></View>;
}

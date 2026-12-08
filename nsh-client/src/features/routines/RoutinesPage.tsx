import { cleanup, effect, keymap, List, localeSettings, Scroll, signal, Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { array, number, object, string, type FeatureClient, type Json, type JsonObject } from "../contracts";
import { createMutation, createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Card, Empty } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { Checkbox } from "../../ui/Checkbox";
import { RoutineWebhookPanel } from "./RoutineWebhookPanel";
import { followUpLine } from "./follow-up";
import { routineSummary } from "./summary";

function initialSchedule(): JsonObject {
  return { kind: "cron", amount: "1", unit: 3600, calendarStyle: "daily", weekday: 1, selectedDays: [], monthDay: 1, minuteStep: 15, hour: 9, minute: 0, at: 0, expression: "", zone: localeSettings().timeZone || "UTC", original: [] };
}

export function RoutinesPage(props: { client: FeatureClient; language?: "zh" | "en" }) {
  const formatFollowUp = (at: number) => {
    const language = props.language ?? "zh";
    const settings = localeSettings();
    const locale = settings.languages.find(value => value.toLowerCase().startsWith(language)) ?? (language === "zh" ? "zh-CN" : "en-US");
    return followUpLine(at, locale, settings.timeZone, Date.now(), language);
  };
  const listing = createRead(props.client, "routines", () => props.client.botId() ? { botId: props.client.botId() } : null);
  effect(() => {
    const botId = props.client.botId();
    if (!botId || !props.client.online() || listing.loading()) return;
    const timer = setTimeout(() => {
      if (props.client.botId() === botId && props.client.online() && !listing.loading()) void listing.refresh();
    }, 3000);
    cleanup(() => clearTimeout(timer));
  });
  const mutation = createMutation(props.client, listing.refresh);
  const editor = signal<JsonObject | null>(null);
  const editorKey = signal(0);
  const webhook = signal<{ botId: string; routine: JsonObject } | null>(null);
  const open = (routine: JsonObject) => { editor.set(routine); editorKey.update(value => value + 1); };
  const act = async (method: string, routine: JsonObject, enabled?: boolean) => {
    const botId = props.client.botId();
    if (!botId) return;
    if (method === "deleteRoutine" || method === "cancelFollowUp") {
      const { action } = await AlertDialog.show({ title: method === "deleteRoutine" ? `删除“${string(routine.name)}”？` : "取消后续任务？", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "delete", label: "删除", role: "destructive" }] });
      if (action !== "delete" || botId !== props.client.botId()) return;
    }
    await mutation.run(method, { botId, id: routine.id ?? null, ...(enabled === undefined ? {} : { enabled }) }, method === "runRoutine" ? "运行 Routine" : "更新 Routine");
  };
  return <View class="flex-1">
    <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center gap-3 border-b border-border px-5">
      <Text role="header" class="flex-1 text-base font-semibold text-foreground">Routines</Text>
      <Button label="刷新" variant="ghost" disabled={listing.loading()} onPress={() => void listing.refresh()} />
      <Button label="新建 Routine…" variant="primary" disabled={!props.client.online() || !props.client.botId()} onPress={() => open({})} />
    </View>
    <If when={!props.client.botId()}><Empty title="先选择一个 Bot" description="Routine 与这个 Bot 关联，按设定时间在独立线程运行。" /></If>
    <If when={props.client.botId()}>
      <If when={listing.error() || mutation.error()}><Text role="alert" class="px-5 py-3 text-sm text-destructive">{listing.error() || mutation.error()}</Text></If>
      <List each={array(object(listing.value()).followUps)} keyExtractor={item => string(object(item).id)} estimatedItemSize={72} class="max-h-40" empty={<View />}>
        {item => <View class="flex-row items-center gap-3 border-b border-border px-5 py-3">
          <View class="flex-1 gap-1"><Text class="text-sm text-foreground">{string(object(item()).note)}</Text><Text class="text-xs text-muted-foreground">{formatFollowUp(number(object(item()).at))}</Text></View>
          <Button label="取消后续任务" variant="ghost" disabled={mutation.blocked()} onPress={() => void act("cancelFollowUp", object(item()))} />
        </View>}
      </List>
      <List each={array(object(listing.value()).routines)} keyExtractor={item => string(object(item).id)} estimatedItemSize={112} class="flex-1" contentClass="p-5 gap-3"
        empty={<Empty title={listing.loading() ? "正在读取 Routine…" : props.client.online() ? "还没有 Routine" : "Host 未连接"} description="新建排程，或在聊天中让 Bot 设定任务。" />}>
        {item => <Card title={string(object(item()).name)}>
          <Text class="text-sm text-muted-foreground">{routineSummary(object(item()), array(object(listing.value()).runs))}</Text>
          <Text class="text-sm text-foreground line-clamp-2">{string(object(item()).instruction)}</Text>
          <If when={object(item()).lastError}><Text class="text-xs text-destructive">{string(object(item()).lastError)}</Text></If>
          <View class="flex-row flex-wrap items-center gap-2">
            <Switch label="已启用" checked={object(item()).enabled === true} disabled={mutation.blocked()} onChange={enabled => void act("setRoutineEnabled", object(item()), enabled)} />
            <View class="flex-1" /><Button label="编辑…" onPress={() => open(object(item()))} />
            <If when={array(object(item()).triggers).map(object).some(trigger => ["webhook", "event"].includes(string(trigger.type)))}><Button label="Webhook…" testID={`routine-webhook-${string(object(item()).id)}`} disabled={!props.client.online() || !props.client.routineWebhook} onPress={() => { const botId = props.client.botId(); if (botId) webhook.set({ botId, routine: object(item()) }); }} /></If>
            <Button label="运行" disabled={mutation.blocked()} onPress={() => void act("runRoutine", object(item()))} />
            <Button label="删除…" variant="ghost" disabled={mutation.blocked()} onPress={() => void act("deleteRoutine", object(item()))} />
          </View>
        </Card>}
      </List>
    </If>
    <Each of={webhook() ? [webhook()!] : []} key={target => JSON.stringify([target.botId, target.routine.id])}>{target => <RoutineWebhookPanel client={props.client} botId={target().botId} routine={target().routine} onClose={() => webhook.set(null)} />}</Each>
    <Each of={editor() ? [{ key: editorKey(), routine: editor() ?? {} }] : []} key={value => value.key}>
      {target => <RoutineEditor client={props.client} routine={target().routine} onClose={() => editor.set(null)} onSaved={() => { editor.set(null); void listing.refresh(); }} />}
    </Each>
  </View>;
}

function RoutineEditor(props: { client: FeatureClient; routine: JsonObject; onClose: () => void; onSaved: () => void }) {
  const botId = props.client.botId();
  const name = signal(string(props.routine.name));
  const instruction = signal(string(props.routine.instruction));
  const timeout = signal(String(number(props.routine.timeoutSeconds, 3600)));
  const folder = signal(string(props.routine.folder));
  const schedule = signal<JsonObject>(initialSchedule());
  const checked = signal("");
  const preview = signal<JsonObject>({});
  const scheduleError = signal("");
  const loaded = signal(false);
  const loading = signal(false);
  const validTimeout = () => /^\d+$/.test(timeout()) && Number(timeout()) >= 1 && Number(timeout()) <= 86400;
  const mutation = createMutation(props.client);
  let generation = 0;
  let disposed = false;
  const validate = async () => {
    if (disposed || !loaded() || mutation.blocked() || botId !== props.client.botId()) return;
    const draft = schedule();
    const ticket = ++generation;
    checked.set("");
    scheduleError.set("");
    try {
      const result = object(await props.client.read("routineSchedule", { draft }));
      if (disposed || ticket !== generation || draft !== schedule() || botId !== props.client.botId()) return;
      preview.set(result); scheduleError.set(""); checked.set(JSON.stringify(draft));
    } catch (failure) { if (!disposed && ticket === generation && draft === schedule() && botId === props.client.botId()) scheduleError.set(String(failure)); }
  };
  const hydrate = async () => {
    if (disposed || loaded() || loading() || botId !== props.client.botId()) return;
    const ticket = ++generation;
    loading.set(true); scheduleError.set(""); checked.set("");
    try {
      const result = object(await props.client.read("routineSchedule", { triggers: props.routine.triggers ?? [], timeZone: string(schedule().zone) }));
      if (disposed || ticket !== generation || botId !== props.client.botId()) return;
      schedule.set({ ...initialSchedule(), ...object(result.draft) }); loaded.set(true);
    } catch (failure) { if (!disposed && ticket === generation && botId === props.client.botId()) scheduleError.set(String(failure)); }
    finally { if (!disposed && ticket === generation) loading.set(false); }
  };
  void hydrate();
  effect(() => {
    schedule();
    if (!loaded()) return;
    const timer = setTimeout(() => void validate(), 300);
    cleanup(() => clearTimeout(timer));
  });
  cleanup(() => { disposed = true; generation++; });
  const update = (change: JsonObject) => {
    if (!loaded() || mutation.blocked() || botId !== props.client.botId()) return;
    checked.set(""); scheduleError.set("");
    schedule.update(value => ({ ...value, ...change }));
  };
  const canSave = () => !disposed && loaded() && !mutation.blocked() && !scheduleError() && botId === props.client.botId()
    && checked() === JSON.stringify(schedule()) && validTimeout() && !!name().trim() && !!instruction().trim();
  const save = async () => {
    if (!canSave()) return;
    const result = await mutation.run("saveRoutine", { botId, ...(props.routine.id ? { id: props.routine.id } : {}), name: name().trim(), instruction: instruction(), triggers: array(preview().triggers), timeoutSeconds: Number(timeout()), folder: folder() || null }, "保存 Routine");
    if (result?.outcome === "succeeded" && botId === props.client.botId()) props.onSaved();
  };
  keymap.bind("mod+s", () => { void save(); });
  return <Dialog title={props.routine.id ? "编辑 Routine" : "新建 Routine"} open onOpenChange={open => { if (!open) props.onClose(); }} footer={<>
    <Button label="取消" onPress={props.onClose} /><Button label={mutation.pending() ? "正在保存…" : "保存"} variant="primary"
      disabled={!canSave()} onPress={() => void save()} />
  </>}>
    <Scroll class="max-h-[560px]" contentClass="gap-4">
      <Field label="名称" value={name()} onChange={name.set} />
      <Field label="任务指令" value={instruction()} onChange={instruction.set} multiline />
      <If when={loaded()} else={<Text role="summary" class="text-sm text-muted-foreground">{loading() ? "正在加载原排程…" : "排程尚未加载，请重试读取。"}</Text>}>
      <Select label="触发方式" value={string(schedule().kind)} onChange={kind => update({ kind: kind ?? "cron" })}
        items={[{ value: "cron", title: "时间排程" }, { value: "interval", title: "固定间隔" }, { value: "once", title: "一次性" }, { value: "webhook", title: "Webhook" }, ...(array(props.routine.triggers).length ? [{ value: "keep", title: "保留 Bot 原排程" }] : [])]} />
      <If when={schedule().kind === "interval"}><View class="flex-row gap-3"><Field label="每隔" value={string(schedule().amount)} onChange={amount => update({ amount })} /><Select label="间隔单位" value={String(number(schedule().unit))} onChange={unit => update({ unit: Number(unit) })} items={[{ value: "1", title: "秒" }, { value: "60", title: "分钟" }, { value: "3600", title: "小时" }, { value: "86400", title: "天" }]} /></View></If>
      <If when={schedule().kind === "once"}><Field label="执行时间（Unix 毫秒）" value={String(number(schedule().at))} onChange={at => update({ at: Number(at) })} description={new Date(number(schedule().at)).toLocaleString()} /></If>
      <If when={schedule().kind === "cron"}>
        <Select label="重复" value={string(schedule().calendarStyle)} onChange={calendarStyle => update({ calendarStyle: calendarStyle ?? "daily" })}
          items={[{ value: "minutes", title: "每隔几分钟" }, { value: "hourly", title: "每小时" }, { value: "daily", title: "每天" }, { value: "weekdays", title: "工作日" }, { value: "weekly", title: "每周" }, { value: "days", title: "指定星期" }, { value: "monthly", title: "每月" }, { value: "custom", title: "自定义 Cron" }]} />
        <If when={schedule().calendarStyle === "minutes"}><Select label="分钟间隔" value={String(number(schedule().minuteStep))} onChange={step => update({ minuteStep: Number(step) })} items={[1, 5, 10, 15, 20, 30].map(value => ({ value: String(value), title: String(value) }))} /></If>
        <If when={schedule().calendarStyle === "days"}><View class="flex-row flex-wrap gap-3"><Each of={["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"]}>{(label, index) => <Checkbox label={label()} checked={array(schedule().selectedDays).includes(index())} onChange={checked => update({ selectedDays: checked ? [...array(schedule().selectedDays), index()].sort((left, right) => Number(left) - Number(right)) : array(schedule().selectedDays).filter(day => day !== index()) })} />}</Each></View></If>
        <If when={schedule().calendarStyle === "monthly"}><Field label="每月几号" value={String(number(schedule().monthDay))} onChange={day => update({ monthDay: Number(day) })} /></If>
        <If when={schedule().calendarStyle === "weekly"}><Select label="星期" value={String(number(schedule().weekday))} onChange={weekday => update({ weekday: Number(weekday) })} items={["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"].map((title, index) => ({ value: String(index), title }))} /></If>
        <If when={schedule().calendarStyle === "custom"}><Field label="Cron 表达式" value={string(schedule().expression)} onChange={expression => update({ expression })} /></If>
        <If when={schedule().calendarStyle !== "custom" && schedule().calendarStyle !== "minutes"}><View class="flex-row gap-3"><If when={schedule().calendarStyle !== "hourly"}><Field label="小时" value={String(number(schedule().hour))} onChange={hour => update({ hour: Number(hour) })} /></If><Field label="分钟" value={String(number(schedule().minute))} onChange={minute => update({ minute: Number(minute) })} /></View></If>
        <Field label="时区" value={string(schedule().zone)} onChange={zone => update({ zone })} />
      </If>
      <Text class="text-sm text-muted-foreground">{checked() === JSON.stringify(schedule()) ? string(preview().summary) || (schedule().kind === "webhook" ? "保存后生成 Webhook。" : "排程已校验。") : scheduleError() ? "排程校验失败。" : "正在由 Host 校验排程…"}</Text>
      <If when={checked() === JSON.stringify(schedule()) && preview().warning}><Text class="text-sm text-destructive">{string(preview().warning)}</Text></If>
      </If>
      <Field label="超时（秒）" value={timeout()} onChange={timeout.set} description="1 秒至 24 小时" error={validTimeout() ? undefined : "请输入 1 到 86400 的整数。"} />
      <Field label="工作目录" value={folder()} onChange={folder.set} placeholder="使用 Bot 的工作目录" />
      <If when={scheduleError()}><Text role="alert" class="text-sm text-destructive">{scheduleError()}</Text><Button label={loaded() ? "重新校验排程" : "重试加载排程"} disabled={loading() || mutation.blocked() || botId !== props.client.botId()} onPress={() => { if (loaded()) void validate(); else void hydrate(); }} /></If>
      <If when={mutation.error()}><Text role="alert" class="text-sm text-destructive">{mutation.error()}</Text></If>
    </Scroll>
  </Dialog>;
}

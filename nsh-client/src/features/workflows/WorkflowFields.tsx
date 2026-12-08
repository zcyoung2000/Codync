import { effect, signal, Text, untracked, View } from "nsh";
import { number, object, string, type Json, type JsonObject } from "../contracts";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { workflowTriggerChange } from "./graph";
import { Button } from "../../ui/Button";
import { Switch } from "../../ui/Switch";

export function WorkflowFields(props: { node: JsonObject; readonly: boolean; onChange: (change: JsonObject) => void }) {
  const fields = () => object(props.node.fields);
  const patch = (key: string, value: Json) => { if (!props.readonly) props.onChange({ fields: { ...fields(), [key]: value } }); };
  const textKey = () => props.node.kind === "agent" ? "task" : props.node.kind === "approval" ? "question" : "text";
  const fontDraft = signal("16");
  let fontIdentity = "";
  effect(() => {
    const identity = JSON.stringify([props.node.id, fields().font]);
    if (fontIdentity !== identity) { fontIdentity = identity; untracked(() => fontDraft.set(String(number(fields().font, 16)))); }
  });
  const validFont = () => /^\d{1,2}$/.test(fontDraft().trim()) && Number(fontDraft()) >= 8 && Number(fontDraft()) <= 96;
  return <View class="gap-3">
    <If when={["prompt", "agent", "approval", "text", "note", "shape"].includes(string(props.node.kind))}>
      <Field label={props.node.kind === "agent" ? "任务" : props.node.kind === "approval" ? "审批问题" : "内容"} multiline value={string(fields()[textKey()])} readonly={props.readonly} onChange={value => patch(textKey(), value)} />
    </If>
    <If when={props.node.kind === "text"}>
      <Field label="文字字号" value={fontDraft()} onChange={fontDraft.set} readonly={props.readonly} description="8–96" />
      <Button label="应用字号" disabled={props.readonly || !validFont()} onPress={() => { if (validFont()) patch("font", Number(fontDraft())); }} />
      <Select label="文字对齐" value={string(fields().align, "leading")} disabled={props.readonly} items={[{ value: "leading", title: "左对齐" }, { value: "center", title: "居中" }, { value: "trailing", title: "右对齐" }]} onChange={value => patch("align", value ?? "leading")} />
      <Switch label="文字粗体" checked={fields().bold === true} disabled={props.readonly} onChange={value => patch("bold", value)} />
    </If>
    <If when={props.node.kind === "agent"}><Field label="Bot ID" value={string(fields().botId)} readonly={props.readonly} onChange={value => patch("botId", value)} /></If>
    <If when={props.node.kind === "condition"}>
      <Select label="匹配方式" value={string(fields().op, "contains")} disabled={props.readonly} items={[{ value: "contains", title: "包含" }, { value: "equals", title: "相等" }, { value: "regex", title: "正则表达式" }, { value: "empty", title: "为空" }]} onChange={value => patch("op", value ?? "contains")} />
      <If when={fields().op !== "empty"}><Field label="匹配值" value={string(fields().value)} readonly={props.readonly} onChange={value => patch("value", value)} /></If>
    </If>
    <If when={props.node.kind === "output"}>
      <Select label="输出位置" value={string(fields().target, "notify")} disabled={props.readonly} items={[{ value: "notify", title: "通知" }, { value: "chat", title: "聊天" }]} onChange={value => patch("target", value ?? "notify")} />
      <If when={fields().target === "chat"}><Field label="接收 Bot ID" value={string(fields().botId)} readonly={props.readonly} onChange={value => patch("botId", value)} /></If>
    </If>
    <If when={props.node.kind === "trigger"}>
      <Select label="触发器" value={string(fields().trigger, "manual")} disabled={props.readonly} items={[{ value: "manual", title: "手动" }, { value: "schedule", title: "排程" }, { value: "webhook", title: "Webhook" }]} onChange={value => {
        if (!props.readonly) props.onChange(workflowTriggerChange(props.node, value ?? "manual"));
      }} />
      <If when={fields().trigger === "schedule"}>
        <Field label="Cron 表达式" value={string(object(props.node.schedule).expression)} readonly={props.readonly} onChange={expression => { if (!props.readonly) props.onChange(workflowTriggerChange(props.node, "schedule", { expression })); }} />
        <Field label="时区" value={string(object(props.node.schedule).timeZone)} readonly={props.readonly} onChange={timeZone => { if (!props.readonly) props.onChange(workflowTriggerChange(props.node, "schedule", { timeZone })); }} />
      </If>
      <If when={fields().trigger === "webhook"}><Text class="text-xs text-muted-foreground">保存后由 Host 分配 Webhook；本视图不显示或更换密钥。</Text></If>
    </If>
    <If when={props.node.kind === "shape"}><Select label="形状" value={string(fields().shape, "rectangle")} disabled={props.readonly} items={["rectangle", "ellipse", "diamond", "triangle"].map(value => ({ value, title: value }))} onChange={value => patch("shape", value ?? "rectangle")} /></If>
    <If when={props.node.kind === "note" || props.node.kind === "shape"}><Select label="色调" value={string(fields()[props.node.kind === "note" ? "tone" : "fill"], "gray")} disabled={props.readonly} items={["yellow", "green", "blue", "violet", "orange", "gray"].map(value => ({ value, title: value }))} onChange={value => patch(props.node.kind === "note" ? "tone" : "fill", value ?? "gray")} /></If>
  </View>;
}

import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { array, object, string, type FeatureClient, type Json, type JsonObject, type MutationResult } from "../../src/features/contracts";
import { RoutinesPage } from "../../src/features/routines/RoutinesPage";
import { ExtensionsPage } from "../../src/features/extensions/ExtensionsPage";
import { UsagePage } from "../../src/features/settings/UsagePage";
import { WorkflowsPage } from "../../src/features/workflows/WorkflowsPage";
import { Button } from "../../src/ui/Button";

export function DomainFixture(props: { failFirstSchedule?: boolean } = {}) {
  const page = signal("routines");
  const request = signal<JsonObject>({});
  const notice = signal("");
  const failScheduleLoad = signal(props.failFirstSchedule === true);
  const recoveredSchedule = signal(false);
  const followUpNote = signal("检查构建");
  const showExistingInterval = signal(false);
  let workflowGraph: JsonObject = { nodes: [{ id: "prompt-a", kind: "prompt", at: { x: 48, y: 48 }, locked: false, fields: { text: "Original prompt" } }], edges: [], strokes: [] };
  let workflowRevision = 7;
  const workflow = () => ({ id: "workflow-a", title: "Review", source: "graph", graph: workflowGraph, revision: workflowRevision, enabled: true });
  const client: FeatureClient = {
    online: () => true, botId: () => "fixture-bot", botConfig: () => ({ id: "fixture-bot", kind: "agent" }),
    notify: notice.set,
    async read(method, body): Promise<Json> {
      if (method === "routineSchedule") {
        if (body.draft && object(body.draft).kind === "keep") return { draft: body.draft, triggers: [{ type: "interval", intervalSeconds: 1800 }], summary: "保留 Bot 的每 30 分钟排程" };
        if (!body.draft && array(body.triggers).some(trigger => object(trigger).type === "interval")) return { draft: { kind: "interval", original: body.triggers }, triggers: body.triggers, summary: "保留 Bot 的每 30 分钟排程" };
        if (!body.draft && failScheduleLoad()) {
          failScheduleLoad.set(false);
          recoveredSchedule.set(true);
          throw new Error("fixture：首次排程读取失败");
        }
        const draft = body.draft ? object(body.draft) : { kind: "cron", calendarStyle: "daily", hour: recoveredSchedule() ? 17 : 9, minute: 0, zone: "UTC", original: [] };
        return { draft, triggers: [{ type: "cron", expression: `${Number(draft.minute)} ${Number(draft.hour)} * * *`, timeZone: string(draft.zone) }], summary: "隔离 fixture 排程预览" };
      }
      if (method === "routines") return { routines: showExistingInterval() ? [{ id: "interval-routine", botId: "fixture-bot", name: "Existing interval", instruction: "Keep original trigger", triggers: [{ type: "interval", intervalSeconds: 1800 }] }] : [], runs: [], followUps: [{ id: "follow-up", botId: "fixture-bot", at: Date.now() - 1, note: followUpNote() }] };
      if (method === "workflows") return { workflows: [workflow()] };
      if (method === "workflow") return { workflow: workflow() };
      if (method === "workflowVersions") return { versions: [] };
      if (method === "workflowRuns") return { runs: [] };
      if (method === "hello") return { backends: [{ id: "fixture", name: "Fixture Agent", available: true }] };
      if (["connectors", "skills", "credentialLogins"].includes(method)) return { items: [] };
      if (method === "usage") return { providers: [{ id: "fixture", name: "Fixture Agent", windows: [{ id: "session-limit", label: "5-hour", percent: 24 }], loginProfiles: [{ id: "work", name: "Work", windows: [{ id: "model-limit", label: "Weekly · Opus", percent: 42 }] }] }], services: [] };
      throw new Error(`fixture 未提供 ${method}`);
    },
    async mutate(method, body, label): Promise<MutationResult> {
      request.set({ method, body });
      if (method === "saveWorkflowGraph") { workflowGraph = object(body.graph); workflowRevision++; return { id: "fixture-api", outcome: "succeeded", message: "隔离 fixture 保存工作流", value: { ok: true, revision: workflowRevision, workflow: workflow() } }; }
      if (method === "saveRoutine" && (!Array.isArray(body.triggers) || "schedule" in body || typeof body.timeoutSeconds !== "number")) throw new Error("saveRoutine 请求不符合官方字段");
      return { id: "fixture-api", outcome: "succeeded", message: `隔离 fixture：${label}`, value: { routine: { ...body, id: "routine-a" } } };
    },
  };
  return <View class="flex-1 bg-background">
    <Button testID="fixture-fail-next-schedule" label={failScheduleLoad() ? "已设置下次排程读取失败" : "模拟下次排程加载失败"} onPress={() => failScheduleLoad.set(true)} />
    <Button label="模拟后台跟进变更" onPress={() => followUpNote.set("后台新增的跟进内容")} />
    <Button label="模拟已有 interval Routine" onPress={() => showExistingInterval.set(true)} />
    <View class="flex-row gap-2 p-2"><Text class="text-xs text-muted-foreground">隔离领域页面 · 无 Host 网络</Text><Each of={["routines", "workflows", "extensions", "usage"]}>{name => <Button label={`展示 ${name()}`} onPress={() => page.set(name())} />}</Each></View>
    <If when={page() === "routines"}><RoutinesPage client={client} /></If>
    <If when={page() === "extensions"}><ExtensionsPage client={client} /></If>
    <If when={page() === "usage"}><UsagePage client={client} language="zh" /></If>
    <If when={page() === "workflows"}><WorkflowsPage client={client} /></If>
    <Text class="text-xs text-muted-foreground" testID="domain-request">{`request:${JSON.stringify(request())}`}</Text>
    <Text class="text-xs text-muted-foreground">{notice()}</Text>
  </View>;
}

mount(() => <Window id="main" title="Codync · isolated domains" defaultSize={{ width: 1200, height: 800 }}><DomainFixture /></Window>);

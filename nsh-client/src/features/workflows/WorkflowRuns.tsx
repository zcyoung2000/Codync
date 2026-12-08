import { cleanup, effect, List, Scroll, signal, Text, untracked, View } from "nsh";
import type { FeatureClient } from "../contracts";
import { string } from "../contracts";
import { Button } from "../../ui/Button";
import { Badge, Card, Empty, Markdown } from "../../ui/Content";
import { runStatus, runTime, WorkflowRunsController } from "./runs";

export function WorkflowRuns(props: { client: FeatureClient; workflowId: string | null; preferredRunId?: string | null }) {
  const revision = signal(0);
  const controller = new WorkflowRunsController(props.client, () => revision.update(value => value + 1));
  const state = () => { revision(); return controller; };
  effect(() => {
    const workflowId = props.workflowId; const online = props.client.online(); const preferred = props.preferredRunId ?? null;
    untracked(() => {
      const changed = controller.observe(workflowId, online);
      if (changed || preferred && controller.selectedRunId !== preferred) void controller.refresh(preferred);
    });
  });
  cleanup(() => controller.dispose());
  return <View class="flex-1">
    <View class="flex-row flex-wrap items-center gap-3 border-b border-border px-4 py-3">
      <Text class="flex-1 text-sm text-muted-foreground">{state().runs.length} 条已加载 · 刷新重新读取最新一页</Text>
      <Button label="刷新运行记录" testID="workflow-runs-refresh" busy={state().loading} disabled={!props.client.online() || state().loading || state().loadingOlder} onPress={() => void controller.refresh()} />
    </View>
    <If when={state().unknown()}><Text role="alert" class="border-b border-border px-4 py-2 text-sm text-destructive">存在结果未确认的工作流操作。原请求保留，刷新、切页和重新打开不会确认成功或自动重发。</Text></If>
    <If when={state().actionLimit()}><Text role="summary" class="px-4 py-2 text-sm text-muted-foreground">本会话已保留 64 条运行操作记录，新目标暂不提交；现有回执不会自动清除。</Text></If>
    <If when={state().error || state().notice}><Text role={state().error ? "alert" : "summary"} class="px-4 py-2 text-sm text-muted-foreground">{state().error || state().notice}</Text></If>
    <If when={!props.client.online()}><Text role="summary" class="px-4 py-2 text-sm text-muted-foreground">Host 未连接，运行记录与操作暂不可用。</Text></If>
    <View class="flex-1 flex-row">
      <View class="w-48 border-r border-border">
        <List each={state().runs} class="flex-1" contentClass="gap-2 p-2" estimatedItemSize={80} keyExtractor={run => run.id}
          empty={<Empty title={state().loading ? "正在读取…" : state().error ? "记录读取失败" : "还没有运行记录"} />}>
          {run => <View class="gap-1"><Button label={`#${run().number} · ${runStatus(run().status)}`} testID={`workflow-run-${run().id}`} selected={state().selectedRunId === run().id} onPress={() => void controller.select(run().id)} /><Text class="px-2 text-xs text-muted-foreground">{runTime(run().startedAt)}</Text></View>}
        </List>
        <If when={state().hasMore}><View class="gap-2 border-t border-border p-2"><Button label="加载更早运行" testID="workflow-runs-older" busy={state().loadingOlder} disabled={!props.client.online() || state().loading || state().loadingOlder || state().atLimit()} onPress={() => void controller.loadOlder()} /><If when={state().atLimit()}><Text class="text-xs text-muted-foreground">已达本地 500 条上限。刷新可重新读取最新记录。</Text></If></View></If>
      </View>
      <Scroll testID="workflow-run-detail" class="flex-1" contentClass="gap-4 p-4">
        <If when={!state().selectedRunId}><Empty title="选择一次运行" description="查看实际运行状态、步骤输入、输出与错误。" /></If>
        <If when={state().detailLoading}><Text class="text-sm text-muted-foreground">正在核对运行详情…</Text></If>
        <If when={state().detailError}><Text role="alert" class="text-sm text-destructive">{state().detailError}</Text><Button label="重新读取详情" onPress={() => void controller.refreshDetail()} /></If>
        <If when={state().detail}>
          <Card title={`运行 #${state().detail!.number}`}>
            <Badge text={runStatus(state().detail!.status)} />
            <Text class="text-xs text-muted-foreground">{`开始 ${runTime(state().detail!.startedAt)}\n结束 ${runTime(state().detail!.endedAt)}\n触发来源 ${string(state().detail!.source)}\n运行 ID ${state().detail!.id}`}</Text>
            <If when={state().detail!.error}><Text role="alert" class="text-sm text-destructive">{string(state().detail!.error)}</Text></If>
            <If when={state().detail!.output}><Markdown text={string(state().detail!.output)} /></If>
            <Button label="停止运行" testID="workflow-run-stop" disabled={!state().canAct("stopWorkflowRun")} onPress={() => void controller.act("stopWorkflowRun")} />
          </Card>
        </If>
        <Each of={state().attempts()} key={attempt => attempt.key}>{attempt => <View class="gap-1 rounded-md border border-border p-3">
          <Text role={attempt().state === "unknown" ? "alert" : "summary"} class={`text-sm ${attempt().state === "unknown" ? "text-destructive" : "text-foreground"}`}>{attempt().state === "pending" ? `${attempt().label}：正在核对与等待回执…` : attempt().state === "accepted" ? `${attempt().label}请求已受理；后续结果以 Host 实际状态为准。` : attempt().result?.message ?? "结果未确认。"}</Text>
          <If when={attempt().result?.id}><Text class="text-xs text-muted-foreground">{`原请求 ${attempt().result!.id}`}</Text></If>
          <If when={attempt().unboundReceipt?.id}><Text class="text-xs text-muted-foreground">{`单独保留的原回执 ${attempt().unboundReceipt!.id} · ${attempt().unboundReceipt!.method ?? "未知方法"}（未重绑本次目标）`}</Text></If>
        </View>}</Each>
        <Each of={state().detail?.steps ?? []} key={step => step.id}>{step => <Card title={step().title || step().nodeId}>
          <View class="flex-row flex-wrap items-center gap-2"><Badge text={runStatus(step().status)} /><Text class="text-xs text-muted-foreground">{`第 ${step().attempt} 次尝试 · ${step().kind ?? ""}`}</Text></View>
          <If when={step().truncated === true}><Text role="summary" class="text-xs text-muted-foreground">Host 已截断此步骤内容；这里显示的不是完整输出。</Text></If>
          <If when={step().input}><Text class="text-xs font-semibold text-muted-foreground">输入</Text><Markdown text={step().input} /></If>
          <If when={typeof step().output === "string"}><Text class="text-xs font-semibold text-muted-foreground">输出</Text><Markdown text={string(step().output) || "（空输出）"} /></If>
          <If when={step().error}><Text role="alert" class="text-sm text-destructive">{string(step().error)}</Text></If>
          <If when={step().branch}><Text class="text-xs text-muted-foreground">{`条件分支 ${string(step().branch)}`}</Text></If>
          <If when={step().status === "approval"}><View class="flex-row flex-wrap gap-2"><Button label="批准步骤" testID={`workflow-approve-${step().id}`} disabled={!state().canAct("decideWorkflowStep", step().id)} onPress={() => void controller.act("decideWorkflowStep", step().id, true)} /><Button label="拒绝步骤" testID={`workflow-reject-${step().id}`} disabled={!state().canAct("decideWorkflowStep", step().id)} onPress={() => void controller.act("decideWorkflowStep", step().id, false)} /></View></If>
          <If when={step().status === "failed"}><Button label="重试步骤" testID={`workflow-retry-${step().id}`} disabled={!state().canAct("retryWorkflowStep", step().id)} onPress={() => void controller.act("retryWorkflowStep", step().id)} /></If>
        </Card>}</Each>
      </Scroll>
    </View>
  </View>;
}

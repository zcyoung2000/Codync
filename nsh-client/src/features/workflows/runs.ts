import { object, type FeatureClient, type Json, type JsonObject, type MutationResult } from "../contracts";

export const RUN_PAGE_SIZE = 20;
export const MAX_LOADED_RUNS = 500;
export type RunSummary = JsonObject & { id: string; number: number; status: string; source: string; startedAt: number };
export type RunStep = JsonObject & { id: string; nodeId: string; requestId: string; attempt: number; status: string; title: string; input: string };
export type RunDetail = RunSummary & { workflowId: string; steps: RunStep[] };
export type RunCursor = { startedAt: number; id: string };
export type RunAction = "stopWorkflowRun" | "retryWorkflowStep" | "decideWorkflowStep";
export type RunAttempt = { key: string; workflowId: string; runId: string; stepId: string | null; method: RunAction; label: string; state: "pending" | "accepted" | "unknown" | "refused"; result?: MutationResult; unboundReceipt?: MutationResult };
type Ledger = { attempts: Map<string, RunAttempt>; listeners: Set<() => void> };
const ledgers = new WeakMap<FeatureClient, Ledger>();

function fail(message: string): never { throw new Error(message); }
function integer(value: unknown): value is number { return typeof value === "number" && Number.isSafeInteger(value) && value >= 0; }
function text(value: unknown): value is string { return typeof value === "string" && value.length > 0; }
function message(error: unknown): string { return error instanceof Error ? error.message : String(error); }
function summary(value: unknown): RunSummary {
  const row = object(value);
  if (!text(row.id) || !integer(row.number) || !integer(row.startedAt) || !text(row.status) || !text(row.source)) fail("运行记录缺少有效身份或时间，未采用该页。");
  return row as RunSummary;
}
function older(row: RunCursor, cursor: RunCursor): boolean { return row.startedAt < cursor.startedAt || row.startedAt === cursor.startedAt && row.id < cursor.id; }

export function parseRunPage(value: unknown, before: RunCursor | null = null): { runs: RunSummary[]; hasMore: boolean } {
  const page = object(value);
  if (!Array.isArray(page.runs) || typeof page.hasMore !== "boolean" || page.runs.length > RUN_PAGE_SIZE || page.hasMore && page.runs.length === 0) fail("运行记录分页格式不正确，原列表保留。");
  const rows = page.runs.map(summary);
  const seen = new Set<string>();
  for (let index = 0; index < rows.length; index++) {
    const row = rows[index];
    if (seen.has(row.id) || (index > 0 && !older(row, rows[index - 1])) || (before && !older(row, before))) fail("运行记录游标或顺序不匹配，原列表保留。");
    seen.add(row.id);
  }
  return { runs: rows, hasMore: page.hasMore };
}

export function parseRunDetail(value: unknown, workflowId: string, runId: string): RunDetail {
  const run = object(object(value).run);
  summary(run);
  if (run.id !== runId || run.workflowId !== workflowId || !Array.isArray(run.steps)) fail("运行详情不属于当前工作流与运行，未采用结果。");
  const seen = new Set<string>();
  for (const value of run.steps) {
    const step = object(value);
    if (!text(step.id) || seen.has(step.id) || !text(step.nodeId) || !text(step.requestId) || !integer(step.attempt)
      || !text(step.status) || typeof step.title !== "string" || typeof step.input !== "string") fail("运行步骤身份不完整，不能执行步骤操作。");
    seen.add(step.id);
  }
  return run as RunDetail;
}

export function runStatus(status: string): string {
  return ({ running: "运行中", approval: "等待审批", stopping: "停止中", done: "已完成", failed: "失败", stopped: "已停止", skipped: "已跳过" } as Record<string, string>)[status] ?? `未知状态：${status}`;
}

export function runTime(value: Json | undefined): string {
  return integer(value) ? new Date(value).toLocaleString() : "—";
}

export class WorkflowRunsController {
  workflowId: string | null = null;
  online = false;
  runs: RunSummary[] = [];
  hasMore = false;
  loading = false;
  loadingOlder = false;
  error = "";
  selectedRunId: string | null = null;
  detail: RunDetail | null = null;
  detailLoading = false;
  detailError = "";
  notice = "";
  private epoch = 0;
  private listTicket = 0;
  private detailTicket = 0;
  private alive = true;
  private ledger: Ledger;
  private listener: () => void;

  constructor(readonly client: FeatureClient, private changed: () => void = () => {}) {
    let ledger = ledgers.get(client);
    if (!ledger) { ledger = { attempts: new Map(), listeners: new Set() }; ledgers.set(client, ledger); }
    this.ledger = ledger;
    this.listener = () => { if (this.alive) this.changed(); };
    ledger.listeners.add(this.listener);
  }

  observe(workflowId: string | null, online: boolean): boolean {
    if (!this.alive || this.workflowId === workflowId && this.online === online) return false;
    this.workflowId = workflowId; this.online = online; this.epoch++; this.listTicket++; this.detailTicket++;
    this.runs = []; this.hasMore = false; this.loading = false; this.loadingOlder = false; this.error = "";
    this.selectedRunId = null; this.detail = null; this.detailLoading = false; this.detailError = ""; this.notice = "";
    this.changed();
    return !!workflowId && online;
  }

  private current(workflowId: string, epoch: number): boolean {
    return this.alive && this.online && this.client.online() && this.workflowId === workflowId && this.epoch === epoch;
  }
  private emitLedger() { for (const listener of this.ledger.listeners) listener(); }
  attempts(): RunAttempt[] { return [...this.ledger.attempts.values()].filter(attempt => attempt.workflowId === this.workflowId && attempt.runId === this.selectedRunId); }
  blocked(): boolean { return [...this.ledger.attempts.values()].some(attempt => attempt.state === "pending" || attempt.state === "unknown"); }
  unknown(): boolean { return [...this.ledger.attempts.values()].some(attempt => attempt.state === "unknown"); }
  atLimit(): boolean { return this.runs.length >= MAX_LOADED_RUNS; }
  actionLimit(): boolean { return this.ledger.attempts.size >= 64; }

  async refresh(preferredRunId: string | null = this.selectedRunId): Promise<void> {
    const workflowId = this.workflowId; if (!workflowId || !this.online || !this.client.online() || !this.alive) return;
    const epoch = this.epoch; const ticket = ++this.listTicket;
    this.loading = true; this.loadingOlder = false; this.error = ""; this.changed();
    try {
      const page = parseRunPage(await this.client.read("workflowRuns", { id: workflowId, limit: RUN_PAGE_SIZE }));
      if (!this.current(workflowId, epoch) || ticket !== this.listTicket) return;
      this.runs = page.runs; this.hasMore = page.hasMore;
      if (!preferredRunId || !this.runs.some(run => run.id === preferredRunId)) {
        this.selectedRunId = null; this.detail = null; this.detailError = ""; this.detailLoading = false; this.detailTicket++;
        if (preferredRunId) this.notice = "最新一页未包含原运行；可加载更早记录后重新选择。";
      } else await this.select(preferredRunId);
    } catch (error) { if (this.current(workflowId, epoch) && ticket === this.listTicket) this.error = message(error); }
    finally { if (this.current(workflowId, epoch) && ticket === this.listTicket) { this.loading = false; this.changed(); } }
  }

  async loadOlder(): Promise<void> {
    const workflowId = this.workflowId; const last = this.runs[this.runs.length - 1];
    if (!workflowId || !last || !this.alive || !this.online || !this.client.online() || this.loading || this.loadingOlder || !this.hasMore || this.atLimit()) return;
    const epoch = this.epoch; const ticket = ++this.listTicket; const before = { startedAt: last.startedAt, id: last.id };
    this.loadingOlder = true; this.error = ""; this.changed();
    try {
      const page = parseRunPage(await this.client.read("workflowRuns", { id: workflowId, limit: RUN_PAGE_SIZE, before }), before);
      if (!this.current(workflowId, epoch) || ticket !== this.listTicket) return;
      if (page.runs.some(row => this.runs.some(existing => existing.id === row.id))) fail("更早记录重复了已加载的运行，原列表保留。");
      const combined = [...this.runs, ...page.runs];
      this.runs = combined.slice(0, MAX_LOADED_RUNS); this.hasMore = page.hasMore || combined.length > MAX_LOADED_RUNS;
    } catch (error) { if (this.current(workflowId, epoch) && ticket === this.listTicket) this.error = message(error); }
    finally { if (this.current(workflowId, epoch) && ticket === this.listTicket) { this.loadingOlder = false; this.changed(); } }
  }

  async select(runId: string): Promise<void> {
    if (!this.runs.some(run => run.id === runId) || !this.alive) return;
    this.selectedRunId = runId; this.detail = null; this.detailError = ""; this.changed();
    await this.refreshDetail();
  }

  async refreshDetail(): Promise<void> {
    const workflowId = this.workflowId; const runId = this.selectedRunId;
    if (!workflowId || !runId || !this.alive || !this.online || !this.client.online() || !this.runs.some(run => run.id === runId)) return;
    const epoch = this.epoch; const ticket = ++this.detailTicket;
    this.detailLoading = true; this.detailError = ""; this.changed();
    try {
      const run = parseRunDetail(await this.client.read("workflowRun", { runId }), workflowId, runId);
      if (this.current(workflowId, epoch) && this.selectedRunId === runId && ticket === this.detailTicket) this.adopt(run);
    } catch (error) { if (this.current(workflowId, epoch) && this.selectedRunId === runId && ticket === this.detailTicket) this.detailError = message(error); }
    finally { if (this.current(workflowId, epoch) && this.selectedRunId === runId && ticket === this.detailTicket) { this.detailLoading = false; this.changed(); } }
  }

  private adopt(run: RunDetail) {
    this.detail = run;
    this.runs = this.runs.map(row => row.id === run.id ? { ...row, status: run.status, endedAt: run.endedAt ?? null, error: run.error ?? null } : row);
  }
  private actionKey(method: RunAction, stepId?: string): string {
    const run = this.detail; const step = run?.steps.find(value => value.id === stepId);
    return JSON.stringify([this.workflowId, run?.id, method === "stopWorkflowRun" ? "stop" : "step", step?.id ?? null, step?.requestId ?? null, step?.attempt ?? null, step?.status ?? null]);
  }
  canAct(method: RunAction, stepId?: string): boolean {
    const run = this.detail;
    if (!this.alive || !this.online || !this.client.online() || this.blocked() || this.detailLoading || this.detailError || !run || run.id !== this.selectedRunId || run.workflowId !== this.workflowId) return false;
    if (this.ledger.attempts.get(this.actionKey(method, stepId))?.state === "accepted") return false;
    if (this.ledger.attempts.size >= 64 && !this.ledger.attempts.has(this.actionKey(method, stepId))) return false;
    if (method === "stopWorkflowRun") return run.status === "running" || run.status === "approval";
    const step = run.steps.find(value => value.id === stepId);
    if (!step || run.status === "stopping" || !["running", "approval", "done", "failed", "stopped"].includes(run.status)) return false;
    return method === "decideWorkflowStep" ? step.status === "approval" && ["running", "approval"].includes(run.status) : step.status === "failed";
  }

  async act(method: RunAction, stepId?: string, approved?: boolean): Promise<void> {
    if (!this.canAct(method, stepId) || method === "decideWorkflowStep" && typeof approved !== "boolean") return;
    const original = this.detail!; const workflowId = original.workflowId; const runId = original.id; const epoch = this.epoch;
    const detailTicket = ++this.detailTicket;
    const step = original.steps.find(value => value.id === stepId); const key = this.actionKey(method, stepId);
    const label = method === "stopWorkflowRun" ? "停止工作流" : method === "retryWorkflowStep" ? "重试工作流步骤" : approved ? "批准工作流步骤" : "拒绝工作流步骤";
    const attempt: RunAttempt = { key, workflowId, runId, stepId: stepId ?? null, method, label, state: "pending" };
    this.ledger.attempts.set(key, attempt); this.emitLedger();
    let dispatched = false;
    try {
      const fresh = parseRunDetail(await this.client.read("workflowRun", { runId }), workflowId, runId);
      if (!this.current(workflowId, epoch) || this.selectedRunId !== runId || detailTicket !== this.detailTicket) fail("选择或详情读取已变化，本次操作未提交。");
      const latestStep = fresh.steps.find(value => value.id === stepId);
      this.adopt(fresh);
      if (fresh.startedAt !== original.startedAt || fresh.status !== original.status || step && (!latestStep || latestStep.nodeId !== step.nodeId || latestStep.requestId !== step.requestId || latestStep.attempt !== step.attempt || latestStep.status !== step.status)) fail("运行或步骤已变化，本次操作未提交；请核对当前详情。");
      const body: JsonObject = method === "stopWorkflowRun" ? { runId } : method === "retryWorkflowStep" ? { stepId: stepId! } : { stepId: stepId!, approved: approved! };
      dispatched = true;
      const result = await this.client.mutate(method, body, label);
      const targetKey = method === "stopWorkflowRun" ? "runId" : "stepId";
      const resultTarget = object(result.target);
      const matched = result.method === method && resultTarget[targetKey] === body[targetKey] && Object.keys(resultTarget).length === 1;
      if (!matched && !(result.outcome === "notSent" && !result.id)) {
        attempt.state = "unknown"; attempt.unboundReceipt = result;
        attempt.result = { id: "", outcome: "unknown", message: "未获得匹配本次运行目标的回执。原回执单独保留，没有按当前运行重绑或自动重发。" };
      } else {
        attempt.result = result;
        attempt.state = result.outcome === "succeeded" && object(result.evidence).kind === "accepted" ? "accepted" : result.outcome === "notSent" || result.outcome === "failed" ? "refused" : "unknown";
        if (attempt.state === "unknown" && result.outcome !== "unknown") attempt.result = { ...result, outcome: "unknown", message: "缺少原操作的受理证据，结果未确认；没有自动重发。" };
      }
      if (attempt.state === "accepted" && this.current(workflowId, epoch) && this.selectedRunId === runId) await this.refreshDetail();
    } catch (error) {
      attempt.state = dispatched ? "unknown" : "refused";
      attempt.result = { id: "", outcome: dispatched ? "unknown" : "notSent", message: message(error) };
    } finally { this.ledger.attempts.set(key, { ...attempt }); this.emitLedger(); }
  }

  dispose() { this.alive = false; this.epoch++; this.listTicket++; this.detailTicket++; this.ledger.listeners.delete(this.listener); }
}

import { computed, signal } from "nsh";
import { array, object, string, type FeatureClient, type FeatureIdentity, type JsonObject, type MutationResult } from "../features/contracts";
import { acceptedThreadModel, botScoped, isWorkQueueMethod, mutationScope, mutationTarget, readContext, sameValue, type WorkQueueMethod } from "./protocol";
import { ChatSession } from "../features/chat/session";
import { canonicalConnectorEdit, connectorOauthValue } from "../features/extensions/source";
import { createThreadNavigation } from "./thread-navigation";

export interface NativeSession {
  poll(): unknown;
  command(name: string, payload: JsonObject): unknown;
  read(method: string, body: JsonObject): Promise<unknown>;
  uploadChunk?(body: JsonObject, bytes: Uint8Array): Promise<unknown>;
  connectorOauth?(method: string, body: JsonObject): Promise<unknown>;
  routineWebhook?(body: JsonObject): Promise<unknown>;
  saveArtifact?(body: JsonObject): Promise<unknown>;
  cancelArtifactSave?(requestId: string, generation: string): boolean;
  openArtifactInBrowser?(body: JsonObject): Promise<unknown>;
  cancelArtifactOpen?(requestId: string, generation: string): boolean;
  saveBotFile?(body: JsonObject): Promise<unknown>;
  cancelBotFileSave?(requestId: string, generation: string): boolean;
  close(): void;
}

export type DomainMutation = (method: string, body: JsonObject, label: string) => Promise<MutationResult>;
export type AppPage = "bots" | "threads" | "workflows" | "computers" | "remote" | "network" | "extensions" | "usage" | "settings" | "memory" | "library" | "routines";

type Waiter = { timer: ReturnType<typeof setTimeout>; test: (state: JsonObject) => JsonObject | null; resolve: (result: JsonObject) => void; reject: (error: Error) => void };

export type CommandTicket = { id: string; sessionId: string; generation: string; name: string; context: JsonObject | null };
type SubmissionFence = { sessionId: string; generation: string; context: JsonObject };
class UncertainAdmission extends Error {}

export function createStore(native: NativeSession) {
  const state = signal<JsonObject>({}, { equals: (left, right) => JSON.stringify(left) === JSON.stringify(right) });
  const roster = signal<JsonObject[]>([], { equals: (left, right) => JSON.stringify(left) === JSON.stringify(right) });
  const notice = signal("");
  const fault = signal("");
  const connectionAction = signal<"connect" | "refresh" | null>(null);
  const selectionAction = signal<string | null>(null);
  const mutationReceipts = signal<MutationResult[]>([]);
  const page = signal<AppPage>("bots");
  const chatSession = new ChatSession();
  const waiters = new Set<Waiter>();
  const pollListeners = new Set<() => void>();
  const pendingScopes = new Set<string>();
  let closed = false;
  const pollBusy = signal(false);
  let timer: ReturnType<typeof setInterval> | undefined;
  let domainMutation: DomainMutation | undefined;
  let sessionId = "";
  const threadNavigation = createThreadNavigation(async target => {
    tick();
    if (closed || !sessionId || fault() || snapshot().online !== true) throw new Error("Host 未就绪，本次未打开线程。");
    const capturedSession = sessionId;
    const activate = async (name: "select" | "loadThread", payload: JsonObject) => {
      const receipt = await command(name, payload);
      const ready = await wait(current => current.sessionId !== capturedSession || current.generation !== receipt.generation
        || current.closed === true || object(current.snapshot).online !== true || current.selecting === false ? current : null);
      const selected = object(ready.snapshot);
      if (closed || fault() || ready.closed === true || ready.sessionId !== capturedSession || ready.generation !== receipt.generation
        || ready.selecting !== false || selected.online !== true || selected.selectedBot !== target.botId
        || (name === "select" ? selected.selectedThread != null : !sameValue(selected.selectedThread, target))) {
        throw new Error("未确认原目标已载入；本次停止打开线程，没有自动重试。");
      }
    };
    if (botId() !== target.botId || state().selecting === true) await activate("select", { botId: target.botId });
    await activate("loadThread", { ...target });
  });
  const snapshot = () => object(state().snapshot);
  const generation = () => string(state().generation);
  const bots = () => roster();
  const botId = computed(() => typeof snapshot().selectedBot === "string" ? string(snapshot().selectedBot) : null);
  const bot = computed(() => bots().find(row => row.id === botId()) ?? {});
  const online = computed(() => !fault() && state().closed !== true && state().selecting !== true && !threadNavigation.state()?.pending && snapshot().online === true);
  const identity = () => JSON.stringify([state().sessionId, generation(), botId(), snapshot().selectedThread, snapshot().historyGeneration]);
  const context = (): FeatureIdentity | null => !closed && online() && sessionId ? { sessionId, generation: generation(), botId: botId(), mainChat: snapshot().selectedThread == null, selectionGeneration: string(snapshot().historyGeneration) } : null;
  const notify = (message: string) => notice.set(message);
  const tick = () => {
    if (closed) return;
    try {
      const next = object(native.poll());
      if (next.busy === true) { pollBusy.set(true); return; }
      if (next.contract !== 1 || !string(next.sessionId)) throw new Error("原生会话协议不匹配。");
      if (sessionId && next.sessionId !== sessionId) throw new Error("原生会话身份已变化，未接收新投影。");
      sessionId = string(next.sessionId);
      if (next.error) throw new Error(string(object(next.error).message, "原生会话投影不可用。"));
      if (object(object(next.snapshot).truncated).budget === true) throw new Error("原生会话投影超过传输预算；该次投影未接收，已保留上次视图，投影恢复前暂停操作。");
      pollBusy.set(false);
      fault.set("");
      state.set(next);
      roster.set(array(object(next.snapshot).bots).map(object));
      for (const listener of pollListeners) listener();
      for (const waiter of [...waiters]) {
        const result = waiter.test(next);
        if (result) { clearTimeout(waiter.timer); waiters.delete(waiter); waiter.resolve(result); }
        else if (next.closed === true) {
          clearTimeout(waiter.timer);
          waiters.delete(waiter);
          waiter.reject(new Error("等待结果结束；请求状态未确认，不会自动重发。"));
        }
      }
    } catch (error) {
      pollBusy.set(true);
      fault.set(error instanceof Error ? error.message : String(error));
      notify(error instanceof Error ? error.message : String(error));
    }
  };
  const wait = (test: Waiter["test"], timeout = 30_000): Promise<JsonObject> => {
    const immediate = test(state());
    if (immediate) return Promise.resolve(immediate);
    if (closed) return Promise.reject(new Error("会话已关闭。"));
    if (waiters.size >= 128) return Promise.reject(new Error("等待中的请求过多。"));
    return new Promise((resolve, reject) => {
      const waiter: Waiter = { timer: setTimeout(() => {
        waiters.delete(waiter);
        reject(new Error("等待原请求回执超时；结果未确认，不会自动重发。"));
      }, timeout), test, resolve, reject };
      waiters.add(waiter);
    });
  };
  const submit = (name: string, payload: JsonObject = {}, fence?: SubmissionFence): CommandTicket => {
    tick();
    if (closed) throw new Error("会话已关闭，本次未提交。");
    if (!sessionId || fault() && name !== "connect" && name !== "refresh") throw new Error(fault() || "原生会话尚未就绪。");
    const capturedSession = sessionId;
    const capturedContext = payload.generation === undefined ? null : readContext(snapshot(), name !== "api" || botScoped(string(payload.method), object(payload.body)));
    const capturedGeneration = generation();
    if (fence && (capturedSession !== fence.sessionId || capturedGeneration !== fence.generation || !sameValue(capturedContext, fence.context))) {
      throw new Error("目标选择在发送前已变化；本次未提交。");
    }
    let admitted: JsonObject;
    try { admitted = object(native.command(name, payload)); }
    catch (error) { if (fence) throw new UncertainAdmission(String(error)); throw error; }
    const requestId = string(admitted.requestId);
    if (fence && (admitted.ok !== true && admitted.ok !== false || admitted.ok === true && !requestId)) throw new UncertainAdmission("原请求的受理编号未确认。");
    if (admitted.ok !== true || !requestId) throw new Error(string(object(admitted.error).message, "原生层未接受请求。"));
    tick();
    return { id: requestId, sessionId: capturedSession, generation: fence ? capturedGeneration : generation(), name, context: capturedContext };
  };
  const complete = (ticket: CommandTicket, timeout = 30_000) => wait(current => {
      if (current.sessionId !== ticket.sessionId) return null;
      const answer = object(object(current.commands)[ticket.id]);
      return answer.pending !== true && typeof answer.ok === "boolean" ? answer : null;
    }, timeout);
  const acknowledge = (name: string, id: string) => {
    if (!closed && id) native.command(name, { id });
  };
  const uploadChunk = (body: JsonObject, bytes: Uint8Array): Promise<unknown> => {
    if (!native.uploadChunk || closed) return Promise.reject(new Error("当前原生会话不支持附件暂存。"));
    return native.uploadChunk(body, bytes);
  };
  const command = async (name: string, payload: JsonObject = {}): Promise<JsonObject> => {
    const ticket = submit(name, payload);
    const result = await complete(ticket);
    if (result.command !== name || result.generation !== ticket.generation || !sameValue(result.context, ticket.context)) throw new Error("命令回执身份不匹配，原回执已保留。");
    if (result.outcome !== "unknown") acknowledge("ackCommand", ticket.id);
    if (result.ok !== true) throw new Error(string(object(result.error).message, "请求未提交。"));
    return { ...result, requestId: ticket.id };
  };
  const mutate = async (method: string, body: JsonObject, label: string, expected?: SubmissionFence): Promise<MutationResult> => {
    tick();
    const scope = mutationScope(method, body);
    const target = mutationTarget(body, method);
    if (!online()) return { id: "", outcome: "notSent", message: "Host 未连接，本次未提交。" };
    const queueAction = isWorkQueueMethod(method);
    if (expected && (sessionId !== expected.sessionId || generation() !== expected.generation || !sameValue(readContext(snapshot(), true), expected.context))) return { id: "", outcome: "notSent", message: "原任务选择代次已变化；本次未提交。" };
    if (queueAction && (!string(body.botId) || !string(body.taskId))) return { id: "", outcome: "notSent", message: "任务或 Bot 目标未明确；本次未提交。" };
    const fence: SubmissionFence | undefined = queueAction ? { sessionId, generation: generation(), context: readContext(snapshot(), true) } : undefined;
    if (pendingScopes.has(scope)) return { id: "", outcome: "notSent", message: "该目标有操作仍在等待回执，本次未提交。" };
    const retained = mutationReceipts().find(receipt => receipt.scope === scope && receipt.outcome === "unknown");
    if (retained) return { ...retained, message: "该目标有结果未确认的操作；原请求保留，未重发。" };
    let ticket: CommandTicket;
    try { ticket = submit("api", { generation: fence?.generation ?? generation(), method, body, label }, fence); }
    catch (error) {
      if (queueAction && error instanceof UncertainAdmission) {
        const receipt: MutationResult = { id: "", method, scope, target, outcome: "unknown", message: `原任务请求受理情况未知；已锁定原 Bot，不会重放。${String(error)}` };
        mutationReceipts.update(current => [...current.filter(previous => previous.outcome === "unknown"), receipt]);
        return receipt;
      }
      return { id: "", method, scope, target, outcome: "notSent", message: String(error) };
    }
    pendingScopes.add(scope);
    let receipt: MutationResult;
    try {
      const result = await complete(ticket, method === "updateConnector" ? 110_000 : 30_000);
      if (result.ok !== true || result.kind !== "featureAction" || result.command !== "api" || result.method !== method || result.scope !== scope
        || result.generation !== ticket.generation || !sameValue(result.context, ticket.context) || !sameValue(result.target, target)
        || !["succeeded", "failed", "notSent", "unknown"].includes(string(result.outcome))) throw new Error("操作回执身份不匹配。");
      const outcome = result.outcome as MutationResult["outcome"];
      if (queueAction
        && (result.sessionId !== ticket.sessionId || result.requestId !== ticket.id)) throw new Error("任务操作原请求身份不匹配。");
      if (queueAction
        && outcome === "succeeded" && (!sameValue(result.value, {}) || object(result.evidence).kind !== "accepted"
          || object(result.evidence).method !== method || object(result.evidence).scope !== scope)) {
        throw new Error("任务操作没有明确的受理回执；实际状态未确认。");
      }
      if (method === "updateConnector" && (result.sessionId !== ticket.sessionId || result.requestId !== ticket.id || outcome === "succeeded" && (!canonicalConnectorEdit(result.value, result.evidence, string(body.id)) || object(result.evidence).method !== method || object(result.evidence).scope !== scope))) throw new Error("配置编辑的原目标或 canonical 回执未确认。");
      if (method === "setThreadModel" && outcome === "succeeded" && !acceptedThreadModel(result.value, result.evidence)) throw new Error("线程模型回执未确认原请求仅修改模型与选项。");
      receipt = { id: ticket.id, method, scope, target, outcome, message: object(result.evidence).kind === "accepted" && outcome === "succeeded" ? `${label}请求已受理；执行结果以 Host 后续状态为准。` : string(result.message, "原请求结果未确认。"),
        ...(result.value !== undefined ? { value: result.value } : {}), ...(result.evidence !== undefined ? { evidence: result.evidence } : {}) };
    } catch (error) { receipt = { id: ticket.id, method, scope, target, outcome: "unknown", message: `原请求结果未确认，未自动重发。${String(error)}` }; }
    mutationReceipts.update(current => [...current.filter(previous => previous.outcome === "unknown" && !(receipt.id && previous.id === receipt.id && previous.scope === receipt.scope)), receipt]);
    pendingScopes.delete(scope);
    if (receipt.outcome !== "unknown") {
      if (method === "updateConnector" || queueAction) {
        try { if (object(native.command("ackCommand", { id: ticket.id })).ok !== true) throw new Error("ACK refused"); }
        catch { receipt = { ...receipt, outcome: "unknown", message: queueAction ? "原任务回执已读取，但终态清理未确认；已封锁原 Bot 的后续操作。" : "原配置回执已读取，但终态清理未确认；已封锁后续扩展操作。" }; mutationReceipts.update(current => [...current.filter(previous => previous.id !== receipt.id), receipt]); }
      } else acknowledge("ackCommand", ticket.id);
    }
    return receipt;
  };
  const startThread = async (botId: string, text: string): Promise<MutationResult> => {
    tick();
    const scope = mutationScope("startWork", { botId });
    const previous = mutationReceipts().find(receipt => receipt.scope === scope && receipt.outcome === "unknown");
    if (previous) return previous;
    if (!online() || botId !== snapshot().selectedBot || pendingScopes.has(scope)) return { id: "", outcome: "notSent", message: "目标已变化、离线或有操作尚待确认；本次未创建线程。" };
    let ticket: CommandTicket;
    try { ticket = submit("startThread", { botId, text, generation: generation() }); }
    catch (error) { return { id: "", outcome: "notSent", message: String(error) }; }
    pendingScopes.add(scope);
    let runtimeId = "";
    let receipt: MutationResult;
    try {
      const acceptance = await complete(ticket, 45_000);
      if (acceptance.command !== "startThread" || acceptance.generation !== ticket.generation || !sameValue(acceptance.context, ticket.context)) throw new Error("创建线程的命令身份不匹配。");
      if (acceptance.ok !== true) {
        receipt = { id: ticket.id, outcome: "notSent", message: string(object(acceptance.error).message, "原生层未创建线程。") };
      } else {
        runtimeId = string(acceptance.runtimeId);
        if (!runtimeId) throw new Error("未获得创建线程的原请求编号。");
        const result = await wait(current => current.sessionId === ticket.sessionId ? array(object(current.snapshot).apiReceipts).map(object).find(row => row.id === runtimeId) ?? null : null, 45_000);
        if (result.botId !== botId) throw new Error("创建线程的回执所属 Bot 不匹配。");
        const outcomes: Record<string, MutationResult["outcome"]> = { Succeeded: "succeeded", Rejected: "failed", NotSent: "notSent", Unknown: "unknown" };
        receipt = { id: runtimeId, outcome: outcomes[string(result.outcome)] ?? "unknown", message: string(result.message, "创建线程的原请求未确认。") };
      }
    } catch (error) { receipt = { id: runtimeId || ticket.id, outcome: "unknown", message: `创建线程的原请求未确认，没有重发。${String(error)}` }; }
    receipt = { ...receipt, scope, method: "startThread" };
    mutationReceipts.update(current => [...current.filter(previous => previous.id !== receipt.id && previous.outcome === "unknown"), receipt]);
    pendingScopes.delete(scope);
    if (receipt.outcome !== "unknown") { acknowledge("ackCommand", ticket.id); if (runtimeId) void command("ackApi", { id: runtimeId }).catch(error => notify(String(error))); }
    return receipt;
  };
  const remember = (receipt: MutationResult) => mutationReceipts.update(current => [...current.filter(previous => previous.outcome === "unknown" && !(receipt.id && previous.id === receipt.id && previous.scope === receipt.scope)), receipt]);
  const unresolved = (scope: string) => mutationReceipts().find(receipt => receipt.scope === scope && receipt.outcome === "unknown");
  const feature: FeatureClient = {
    online, botId, context,
    botConfig: () => ({ ...object(bot().config), id: bot().id ?? null, backend: bot().backend ?? null, name: bot().name ?? null }),
    async read(method, body) {
      tick();
      const scoped = botScoped(method, body);
      const selected = botId();
      if (!online() || scoped && (!selected || body.botId !== undefined && body.botId !== selected)) throw new Error("当前目标不可读取。");
      const epoch = generation();
      const captured = scoped ? identity() : JSON.stringify([sessionId, epoch]);
      const context = readContext(snapshot(), scoped);
      const request: JsonObject = scoped ? { ...body, botId: selected, generation: epoch } : { ...body, generation: epoch };
      const answer = object(await native.read(method, request));
      tick();
      if (closed || !online() || captured !== (scoped ? identity() : JSON.stringify([sessionId, generation()]))) throw new Error("读取期间目标已变化，已丢弃结果。");
      if (answer.sessionId !== sessionId || answer.botId !== (scoped ? selected : null) || answer.generation !== epoch || answer.method !== method
        || !/^[0-9]{1,20}$/.test(string(answer.requestId)) || !sameValue(answer.context, context) || !sameValue(answer.request, request)) throw new Error("读取结果身份不匹配。");
      if (answer.ok !== true) throw new Error(string(object(answer.error).message, "Host 读取失败。"));
      if (method === "threadHistory" && !sameValue(answer.scope, { kind: "thread", botId: request.botId, taskId: body.taskId, threadId: body.threadId, cursor: body.cursor })) throw new Error("线程历史读取范围不匹配。");
      if (method === "mainHistory" && !sameValue(answer.scope, { kind: "mainHistory", botId: request.botId, cursor: body.cursor })) throw new Error("主聊天历史读取范围不匹配。");
      if ((method === "readArtifact" || method === "readUpload") && !sameValue(object(answer.value).target, request)) throw new Error("文件返回目标不匹配。");
      return answer.value ?? null;
    },
    async saveArtifact(requestId, artifact) {
      tick();
      const captured = context();
      const selected = botId();
      if (!native.saveArtifact || !captured || !captured.mainChat || !selected || artifact.botId !== selected
        || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(requestId)) {
        throw new Error("当前会话不支持保存此 Artifact，或原 Bot 主聊天目标已变化。");
      }
      const body = { requestId, botId: selected, generation: captured.generation, artifact };
      const result = object(await native.saveArtifact(body));
      tick();
      if (result.method !== "saveArtifact" || result.sessionId !== captured.sessionId || result.requestId !== requestId
        || result.generation !== captured.generation || result.botId !== selected || result.artifactId !== artifact.id
        || !["saved", "cancelled", "failed"].includes(string(result.outcome))) {
        native.cancelArtifactSave?.(requestId, captured.generation);
        throw new Error("Artifact 保存回执身份或目标不匹配；没有重试。");
      }
      return result;
    },
    cancelArtifactSave(requestId, expectedGeneration) {
      if (closed || !native.cancelArtifactSave) return false;
      return native.cancelArtifactSave(requestId, expectedGeneration);
    },
    async openArtifactInBrowser(requestId, artifact) {
      tick();
      const captured = context();
      const selected = botId();
      if (!native.openArtifactInBrowser || !captured?.mainChat || !selected || artifact.botId !== selected
        || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(requestId)) {
        throw new Error("当前会话不支持打开此 Artifact，或原 Bot 主聊天目标已变化。");
      }
      const body = { requestId, botId: selected, generation: captured.generation, artifact };
      const result = object(await native.openArtifactInBrowser(body));
      tick();
      if (result.method !== "openArtifactInBrowser" || result.sessionId !== captured.sessionId || result.requestId !== requestId
        || result.generation !== captured.generation || result.botId !== selected || result.artifactId !== artifact.id
        || !["opened", "cancelled", "failed"].includes(string(result.outcome))) {
        native.cancelArtifactOpen?.(requestId, captured.generation);
        throw new Error("Artifact 打开回执身份不匹配；没有自动重试。");
      }
      return result;
    },
    cancelArtifactOpen(requestId, expectedGeneration) {
      if (closed || !native.cancelArtifactOpen) return false;
      return native.cancelArtifactOpen(requestId, expectedGeneration);
    },
    async saveBotFile(requestId, target) {
      tick();
      const captured = context();
      const selected = botId();
      if (!native.saveBotFile || !captured?.mainChat || !selected || target.botId !== selected
        || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(requestId)) {
        throw new Error("当前会话不支持保存此 Bot 文件，或原 Bot 主聊天目标已变化。");
      }
      const body = { requestId, botId: selected, generation: captured.generation, entryId: target.entryId,
        file: { id: target.id, name: target.name, size: target.size, sha256: target.sha256 } };
      const result = object(await native.saveBotFile(body));
      tick();
      if (result.method !== "saveBotFile" || result.sessionId !== captured.sessionId || result.requestId !== requestId
        || result.generation !== captured.generation || result.botId !== selected || result.entryId !== target.entryId
        || result.fileId !== target.id || !["saved", "cancelled", "failed"].includes(string(result.outcome))) {
        native.cancelBotFileSave?.(requestId, captured.generation);
        throw new Error("Bot 文件保存回执身份不匹配；没有自动重试。");
      }
      return result;
    },
    cancelBotFileSave(requestId, expectedGeneration) {
      if (closed || !native.cancelBotFileSave) return false;
      return native.cancelBotFileSave(requestId, expectedGeneration);
    },
    async mutate(method, body, label) {
      if (!online()) return { id: "", outcome: "notSent", message: "Host 未连接，本次未提交。" };
      return domainMutation ? domainMutation(method, body, label) : mutate(method, body, label);
    },
    async connectorOauth(id, consume) {
      tick();
      const scope = mutationScope("connectorSignIn", { id });
      const target = { id };
      const previous = unresolved(scope);
      if (previous) return { ...previous, message: "原扩展操作结果未知，未重启登录流程。" };
      const captured = context();
      if (!captured || !native.connectorOauth || pendingScopes.has(scope)) return { id: "", outcome: "notSent", message: "本地 Host 未就绪、不支持此能力或扩展操作尚在等待，本次未提交。" };
      pendingScopes.add(scope);
      let requestId = "";
      let receipt: MutationResult;
      try {
        const result = object(await native.connectorOauth("connectorSignIn", { generation: captured.generation, id, showsCode: true }));
        tick(); requestId = string(result.requestId);
        if (!/^[0-9]{1,20}$/.test(requestId) || result.sessionId !== captured.sessionId || result.generation !== captured.generation || result.command !== "api" || result.method !== "connectorSignIn" || result.scope !== scope || !sameValue(result.target, target) || !sameValue(result.context, { online: true }) || result.ok !== true || result.kind !== "featureAction") throw new Error("OAuth 原请求身份不匹配。");
        const outcome = string(result.outcome);
        if (!["succeeded", "failed", "notSent", "unknown"].includes(outcome)) throw new Error("OAuth 回执状态无效。");
        const retained = object(object(state().commands)[requestId]);
        if (retained.pending === true || retained.awaitingConsumer === true || retained.sessionId !== captured.sessionId || retained.requestId !== requestId || retained.generation !== captured.generation || retained.method !== "connectorSignIn" || retained.scope !== scope || !sameValue(retained.target, target) || retained.outcome !== outcome) throw new Error("OAuth 消费终态尚未确认。");
        if (outcome === "succeeded") {
          const value = connectorOauthValue(result.value);
          const current = context();
          if (!value || object(result.evidence).kind !== "accepted" || object(result.evidence).method !== "connectorSignIn" || object(result.evidence).scope !== scope || !current || current.sessionId !== captured.sessionId || current.generation !== captured.generation || !consume(value)) throw new Error("登录启动信息未交付原界面；未重放。");
        }
        receipt = { id: requestId, method: "connectorSignIn", scope, target, outcome: outcome as MutationResult["outcome"], message: outcome === "succeeded" ? "登录流程已启动，尚未确认登录完成。请完成登录后刷新状态。" : outcome === "unknown" ? "原登录请求结果未知；未自动重新登录。" : "本次登录流程未完成，没有自动重试。", ...(outcome === "succeeded" ? { evidence: { kind: "accepted" } } : {}) };
      } catch { receipt = { id: requestId, method: "connectorSignIn", scope, target, outcome: "unknown", message: "登录请求或一次性信息交付中断；结果未知，已封锁后续扩展操作。" }; }
      remember(receipt); pendingScopes.delete(scope);
      if (receipt.outcome !== "unknown") {
        try { if (object(native.command("ackCommand", { id: receipt.id })).ok !== true) throw new Error("ACK refused"); }
        catch { receipt = { ...receipt, outcome: "unknown", message: "登录回执终态清理未确认；已封锁后续扩展操作，不会重新登录。" }; remember(receipt); }
      }
      return receipt;
    },
    async routineWebhook(target, consume) {
      tick();
      const scope = JSON.stringify(["routineWebhook", target.botId, target.id]);
      const previous = unresolved(scope);
      if (previous) return { ...previous, message: "原 Webhook 操作结果未知；未重新读取或轮换。" };
      const captured = context();
      if (!captured || !captured.mainChat || captured.botId !== target.botId || !native.routineWebhook || pendingScopes.has(scope)) return { id: "", outcome: "notSent", message: "需在原 Bot 的在线主聊天读取已保存 Routine，本次未提交。" };
      pendingScopes.add(scope);
      let requestId = ""; let dispatched = false;
      let receipt: MutationResult;
      try {
        const listing = object(await feature.read("routines", { botId: target.botId }));
        const routine = array(listing.routines).map(object).find(row => row.id === target.id && row.botId === target.botId);
        if (!sameValue(context(), captured) || !routine || !array(routine.triggers).map(object).some(trigger => ["webhook", "event"].includes(string(trigger.type)))) throw new Error("原 Routine 未保存为 Webhook/event 或身份已变化。");
        dispatched = true;
        const result = object(await native.routineWebhook({ generation: captured.generation, botId: target.botId, id: target.id, rotate: target.rotate }));
        tick(); requestId = string(result.requestId);
        if (!/^[0-9]{1,20}$/.test(requestId) || result.sessionId !== captured.sessionId || result.generation !== captured.generation || result.selectionGeneration !== captured.selectionGeneration || result.botId !== target.botId || result.routineId !== target.id || result.rotate !== target.rotate || !["succeeded", "failed", "notSent", "unknown"].includes(string(result.outcome))) throw new Error("Webhook 原请求身份不匹配。");
        if (result.outcome === "succeeded") {
          const value = object(result.value);
          if (!sameValue(context(), captured) || !(value.url === null || typeof value.url === "string") || typeof value.localUrl !== "string" || typeof value.key !== "string" || !value.key || typeof value.needsAccount !== "boolean" || typeof value.connected !== "boolean" || !consume({ url: value.url, localUrl: value.localUrl, key: value.key, needsAccount: value.needsAccount, connected: value.connected })) throw new Error("Webhook 凭据未交付原界面，结果保持未知。");
        }
        receipt = { id: requestId, scope, method: "routineWebhook", target: { ...target }, outcome: result.outcome as MutationResult["outcome"], message: result.outcome === "succeeded" ? target.rotate ? "原 Routine 的新密钥已交付。" : "原 Routine 的 Webhook 已读取。" : result.outcome === "unknown" ? "原 Webhook 结果未知；未自动重复操作。" : "Webhook 请求未完成，没有自动重试。" };
      } catch { receipt = { id: requestId, scope, method: "routineWebhook", target: { ...target }, outcome: dispatched ? "unknown" : "notSent", message: dispatched ? "Webhook 请求或凭据交付中断；结果未知，已封锁原目标。" : "未确认原身份与已保存 Routine，本次未请求凭据。" }; }
      remember(receipt); pendingScopes.delete(scope);
      return receipt;
    },
    notify,
  };
  const start = () => { if (!timer && !closed) { tick(); timer = setInterval(tick, 80); } };
  const close = () => {
    if (closed) return;
    closed = true;
    pollBusy.set(true);
    state.set({ ...state(), closed: true });
    for (const listener of pollListeners) listener();
    pollListeners.clear();
    if (timer) clearInterval(timer);
    for (const waiter of waiters) { clearTimeout(waiter.timer); waiter.reject(new Error("会话已关闭；未自动重发请求。")); }
    waiters.clear();
    native.close();
  };
  start();
  const runConnectionAction = async (action: "connect" | "refresh") => {
    if (connectionAction() !== null) return;
    connectionAction.set(action);
    try { await command(action); }
    catch (error) { notify(String(error)); }
    finally { connectionAction.set(null); }
  };
  const selectBot = async (selected: string) => {
    tick();
    if (!selected || selectionAction() !== null || threadNavigation.state()?.pending
      || selected === botId() && snapshot().selectedThread == null && state().selecting !== true) return;
    selectionAction.set(selected);
    try { await command("select", { botId: selected }); }
    catch (error) { notify(String(error)); }
    finally { selectionAction.set(null); }
  };
  const openThread = (target: { botId: string; taskId: string; threadId: string }) => selectionAction() === null ? threadNavigation.open(target) : Promise.resolve(false);
  const retryThreadOpen = () => selectionAction() === null ? threadNavigation.retry() : Promise.resolve(false);
  const computer = computed(() => {
    if (closed || pollBusy() || state().closed === true || !sessionId) return null;
    const value = object(object(state().snapshot).computer);
    return typeof value.id === "string" && value.id && typeof value.name === "string" && value.name
      ? { id: value.id, name: value.name } : null;
  });
  return {
    state: () => state(), snapshot, bots, bot, botId, generation, identity, computer, online, notice: () => notice(), notify, fault: () => fault(), connectionAction: () => connectionAction(), selectionAction: () => selectionAction(), mutationReceipts: () => mutationReceipts(),
    feature, command, submit, complete, acknowledge, wait, tick, close, page, chatSession, startThread,
    mutateWorkQueue: (method: WorkQueueMethod, body: JsonObject, label: string, expected: SubmissionFence) => mutate(method, body, label, expected),
    subscribePoll: (listener: () => void) => { pollListeners.add(listener); return () => { pollListeners.delete(listener); }; },
    openThread, retryThreadOpen, threadOpenState: threadNavigation.state,
    preparedChat: typeof native.uploadChunk === "function", uploadChunk,
    connect: () => runConnectionAction("connect"),
    refresh: () => runConnectionAction("refresh"),
    select: selectBot,
    bindMutations: (adapter: DomainMutation) => { domainMutation = adapter; },
  };
}

export type AppStore = ReturnType<typeof createStore>;

import { batch, signal } from "nsh";
import type { MutationMap, ReadMap, RemoteResult } from "../features/remote/contract";
import type { RemoteLifecycle, RemoteNativePort, RemoteSessionClient } from "../features/remote/session-contract";
import { boundedRemoteJson, remoteId, remoteObject, RemoteSessionState } from "./remote-state";

const clients = new WeakMap<RemoteNativePort, RemoteSessionClient>();

function copyBody<Body>(body: Body): Body {
  const serialized = JSON.stringify(body);
  if (!serialized || serialized.length > 32 * 1024) throw new Error("Remote 输入无效；未提交。");
  return JSON.parse(serialized) as Body;
}

function lifecycleCopy(value: RemoteLifecycle): RemoteLifecycle {
  return { ...value, pending: value.pending ? { ...value.pending } : null, receipts: value.receipts.map(receipt => ({ ...receipt })) };
}

function projectionValue<Method extends keyof ReadMap>(method: Method, value: unknown): ReadMap[Method]["output"] {
  const data = remoteObject(value);
  if (!data || !boundedRemoteJson(data)) throw new Error("Remote 返回数据不符合冻结契约。");
  if (method === "overview") {
    if (!Number.isSafeInteger(data.revision) || (data.revision as number) < 0 || !remoteObject(data.account) || !remoteObject(data.capabilities)
      || !remoteObject(data.ssh) || !remoteObject(data.cloud) || !remoteObject(data.errors) || !Array.isArray(data.managed) || !Array.isArray(data.computers)) throw new Error("Remote overview 无效。");
  } else if (method === "joinPreview" || method === "leavePreview") {
    if (typeof data.token !== "string" || !data.token || typeof data.computerId !== "string" || typeof data.computerRevision !== "string"
      || data.userId !== null && typeof data.userId !== "string" || typeof data.namesKnown !== "boolean" || !Array.isArray(data.names)
      || !data.names.every(name => typeof name === "string") || typeof data.expiresAt !== "number" || !Number.isFinite(data.expiresAt)) throw new Error("Remote preview 无效。");
  } else throw new Error("此 Remote 读取未接通。");
  return data as ReadMap[Method]["output"];
}

export function createRemoteSessionClient(port: RemoteNativePort): RemoteSessionClient {
  const existing = clients.get(port);
  if (existing) return existing;
  const state = new RemoteSessionState();
  let current = state.snapshot();
  let serialized = JSON.stringify(current);
  let alive = true;
  const lifecycle = signal(current);
  const scope = signal<string | null>(null);
  const revision = signal(0);

  function publish(): void {
    const next = state.snapshot();
    const scopeChanged = next.scope !== current.scope;
    const revisionChanged = next.revision !== current.revision;
    const nextSerialized = JSON.stringify(next);
    current = next;
    const lifecycleChanged = nextSerialized !== serialized;
    serialized = nextSerialized;
    batch(() => {
      if (scopeChanged) scope.set(next.scope);
      if (revisionChanged) revision.set(next.revision);
      if (lifecycleChanged) lifecycle.set(next);
    });
  }

  function sync(): void {
    if (!alive) return;
    try { state.observe(port.poll()); }
    catch { state.fail(); }
    publish();
  }

  async function readRemote<Method extends keyof ReadMap>(method: Method, body: ReadMap[Method]["input"]): Promise<{ scope: string; value: ReadMap[Method]["output"] }> {
    sync();
    const captured = state.snapshot();
    if (!alive || !captured.scope || body.expectedScope !== captured.scope || captured.error || method === "sshConfig") throw new Error("Remote 读取当前不可用。");
    const input = copyBody(body);
    const requestedReceiptId = method === "receipt" && "receiptId" in input ? input.receiptId : null;
    if (method === "receipt" && !remoteId(requestedReceiptId)) throw new Error("Remote 原回执编号无效。");
    let reply: unknown;
    try { reply = await port.readRemote(method, input); }
    catch { sync(); throw new Error("Remote 读取未完成；未重新提交。"); }
    sync();
    const latest = state.snapshot();
    const envelope = remoteObject(reply);
    if (!alive || latest.epoch !== captured.epoch || latest.scope !== captured.scope || !envelope || envelope.scope !== captured.scope) throw new Error("Remote 读取属于已失效的身份。");
    if (method === "receipt") {
      const receipt = latest.receipts.find(item => item.id === requestedReceiptId);
      if (!receipt) throw new Error("没有可关联的原 Remote 回执。");
      const result = state.acceptReceiptRead(receipt.scope, receipt.id, envelope.value);
      publish();
      if (!result) throw new Error("Remote 原回执证据不一致。");
      return { scope: captured.scope, value: result as ReadMap[Method]["output"] };
    }
    const value = projectionValue(method, envelope.value);
    if (method === "overview") {
      const projection = remoteObject(value);
      if (!projection || (projection.revision as number) < latest.revision) throw new Error("Remote 投影已过期。");
    }
    return { scope: captured.scope, value };
  }

  async function mutateRemote<Action extends keyof MutationMap>(action: Action, body: MutationMap[Action] & { expectedScope: string }, label: string): Promise<RemoteResult> {
    const refusal: RemoteResult = { scope: body.expectedScope, id: "", outcome: "notSent", message: "Remote 当前未接纳此操作；未提交。" };
    if (!alive || action.startsWith("ssh") || !remoteId(body.expectedScope) || !label || label.length > 256 || /[\u0000-\u001f\u007f]/.test(label)) return refusal;
    let input: typeof body;
    try { input = copyBody(body); }
    catch { return refusal; }
    sync();
    const request = state.begin(action, input.expectedScope);
    if (!request) return refusal;
    publish();
    let pending: Promise<unknown>;
    try { pending = port.mutateRemote(action, input, label); }
    catch {
      const result = state.complete(request, null);
      sync(); publish();
      return result;
    }
    sync();
    let reply: unknown;
    try { reply = await pending; }
    catch { reply = null; }
    const result = state.complete(request, reply);
    sync(); publish();
    return result;
  }

  function consumeReceipt(originalScope: string, receiptId: string): boolean {
    if (!alive) return false;
    const consumed = state.consume(originalScope, receiptId);
    publish();
    return consumed;
  }

  async function acknowledgeReceipt(originalScope: string, receiptId: string): Promise<boolean> {
    if (!alive) return false;
    sync();
    const request = state.beginAcknowledgement(originalScope, receiptId);
    if (!request) return false;
    publish();
    let reply: unknown;
    try { reply = await port.acknowledge({ ...request }); }
    catch { reply = null; }
    const acknowledged = state.completeAcknowledgement(request, reply);
    sync(); publish();
    return acknowledged;
  }

  const client: RemoteSessionClient = {
    scope: () => scope(), revision: () => revision(), lifecycle: () => lifecycleCopy(lifecycle()),
    sync, readRemote, mutateRemote, consumeReceipt, acknowledgeReceipt,
    stop() { if (alive) { alive = false; state.stop(); publish(); } },
  };
  clients.set(port, client);
  return client;
}

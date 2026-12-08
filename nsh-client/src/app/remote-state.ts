import type { Json } from "../features/contracts";
import type { RemoteResult } from "../features/remote/contract";
import type { RemoteAction, RemoteLifecycle, RemoteOutcome, RemotePhase, RemoteReceipt } from "../features/remote/session-contract";

type WireReceipt = Omit<RemoteReceipt, "acknowledgement">;
type Poll = {
  scope: string | null;
  revision: number;
  locked: boolean;
  starting: boolean;
  error: string | null;
  configured: boolean;
  active: boolean;
  closed: boolean;
  receipts: WireReceipt[];
};
export type RemoteRequest = { sequence: number; scope: string; action: RemoteAction };
type Pending = RemoteRequest & { id: string | null; unknown: boolean };
type Retained = RemoteReceipt & { nativeUnknown: boolean };
export type RemoteAcknowledgement = { expectedScope: string; originalScope: string; receiptId: string };

const actions = new Set<string>([
  "beginSignIn", "finishSignIn", "cancelSignIn", "signOut", "deleteAccount", "setCloud", "setRelay", "setApproval", "setAssistants",
  "joinAccount", "leaveAccount", "removeAccountComputer", "pairingOffer", "clearPairingOffer", "decidePairing", "decideAccess", "revokeDevice",
  "sshSave", "sshRemove", "sshConnect", "sshDisconnect", "sshTrustHostKey", "sshInstall", "sshConfigAccess",
  "cloudSaveKey", "cloudRemoveKey", "cloudCreate", "cloudRename", "cloudDeleteSnapshots", "cloudDelete",
]);
const outcomes = new Set<string>(["queued", "dispatched", "unknown", "succeeded", "failed", "notSent"]);
const identityActions = new Set<string>(["finishSignIn", "signOut", "deleteAccount"]);
const capacity = 64;

export function remoteObject(value: unknown): Record<string, unknown> | null {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : null;
}

export function remoteId(value: unknown): value is string {
  return typeof value === "string" && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value);
}

export function terminalRemoteOutcome(outcome: RemoteOutcome): boolean {
  return outcome === "succeeded" || outcome === "failed" || outcome === "notSent";
}

function jsonValue(value: unknown, depth = 0): value is Json {
  if (value === null || typeof value === "string" || typeof value === "boolean") return true;
  if (typeof value === "number") return Number.isFinite(value);
  if (depth >= 64 || typeof value !== "object") return false;
  return Array.isArray(value) ? value.every(item => jsonValue(item, depth + 1))
    : Object.values(value).every(item => jsonValue(item, depth + 1));
}

export function boundedRemoteJson(value: unknown): value is Json {
  if (!jsonValue(value)) return false;
  const serialized = JSON.stringify(value);
  return typeof serialized === "string" && serialized.length <= 4 * 1024 * 1024;
}

function receiptKey(scope: string, id: string): string { return `${scope}:${id}`; }

function wireReceipt(value: unknown): WireReceipt | null {
  const receipt = remoteObject(value);
  if (!receipt || !remoteId(receipt.id) || !remoteId(receipt.scope) || typeof receipt.action !== "string" || !actions.has(receipt.action)
    || typeof receipt.outcome !== "string" || !outcomes.has(receipt.outcome)
    || receipt.nextScope !== null && !remoteId(receipt.nextScope)
    || Object.keys(receipt).some(key => !["id", "scope", "action", "outcome", "nextScope"].includes(key))) return null;
  if (receipt.nextScope !== null && (receipt.outcome !== "succeeded" || !identityActions.has(receipt.action) || receipt.nextScope === receipt.scope)) return null;
  return { id: receipt.id, scope: receipt.scope, action: receipt.action as RemoteAction, outcome: receipt.outcome as RemoteOutcome, nextScope: receipt.nextScope };
}

function nativePoll(value: unknown): Poll | null {
  const poll = remoteObject(value);
  if (!poll || poll.scope !== null && !remoteId(poll.scope) || !Number.isSafeInteger(poll.revision) || (poll.revision as number) < 0
    || ![poll.locked, poll.starting, poll.configured, poll.active, poll.closed].every(flag => typeof flag === "boolean")
    || poll.error !== null && typeof poll.error !== "string" || !Array.isArray(poll.receipts) || poll.receipts.length > 32) return null;
  const receipts: WireReceipt[] = [];
  const seen = new Set<string>();
  for (const value of poll.receipts) {
    const receipt = wireReceipt(value);
    if (!receipt || seen.has(receipt.id)) return null;
    seen.add(receipt.id); receipts.push(receipt);
  }
  if (poll.active && (!poll.configured || poll.closed) || !poll.active && !poll.closed && poll.scope !== null) return null;
  return {
    scope: poll.scope as string | null, revision: poll.revision as number, locked: poll.locked as boolean, starting: poll.starting as boolean,
    error: poll.error === null ? null : "Remote 会话状态不可用。", configured: poll.configured as boolean, active: poll.active as boolean,
    closed: poll.closed as boolean, receipts,
  };
}

export function remoteResult(value: unknown, originalScope: string, action: RemoteAction): RemoteResult | null {
  const result = remoteObject(value);
  if (!result || result.scope !== originalScope || typeof result.id !== "string"
    || typeof result.outcome !== "string" || !["succeeded", "failed", "notSent", "unknown"].includes(result.outcome)
    || !(remoteId(result.id) || result.id === "" && result.outcome === "notSent") || typeof result.message !== "string"
    || Object.keys(result).some(key => !["scope", "id", "outcome", "message", "value", "nextScope"].includes(key))) return null;
  if (result.nextScope !== undefined && (!remoteId(result.nextScope) || result.nextScope === originalScope
    || result.outcome !== "succeeded" || !identityActions.has(action))) return null;
  if (result.value !== undefined && !boundedRemoteJson(result.value)) return null;
  const parsed: RemoteResult = { scope: originalScope, id: result.id, outcome: result.outcome as RemoteResult["outcome"], message: "原 Remote 操作回执；未自动重发。" };
  if (result.nextScope !== undefined) parsed.nextScope = result.nextScope as string;
  if (result.value !== undefined) parsed.value = result.value as Json;
  return parsed;
}

export class RemoteSessionState {
  private poll: Poll | null = null;
  private retained = new Map<string, Retained>();
  private pending: Pending | null = null;
  private sequence = 0;
  private epoch = 0;
  private stopped = false;
  private fault = false;
  private identityRevisionScope: string | null = null;

  private visibleScope(): string | null {
    return this.stopped || this.fault || this.poll?.closed || this.poll?.error || this.pending && identityActions.has(this.pending.action) ? null : this.poll?.scope ?? null;
  }

  snapshot(): RemoteLifecycle {
    const scope = this.visibleScope();
    const receipts = [...this.retained.values()].map(({ nativeUnknown, ...receipt }) => ({ ...receipt }));
    const unknown = this.pending?.unknown || receipts.some(receipt => receipt.outcome === "unknown");
    const waiting = !!this.pending || receipts.some(receipt => receipt.outcome === "queued" || receipt.outcome === "dispatched");
    let phase: RemotePhase;
    if (this.stopped || this.poll?.closed) phase = "closed";
    else if (unknown) phase = "unknownLocked";
    else if (this.fault || this.poll?.error) phase = "failed";
    else if (this.pending && identityActions.has(this.pending.action)) phase = "transitioning";
    else if (!this.poll) phase = "unobserved";
    else if (!this.poll.active) phase = "notStarted";
    else if (this.poll.starting) phase = "starting";
    else if (waiting || this.poll.locked && scope !== null) phase = "pending";
    else if (scope === null || this.poll.locked || this.retained.size >= capacity) phase = "blocked";
    else phase = "ready";
    return {
      phase, scope, epoch: this.epoch, revision: this.poll?.revision ?? 0, configured: this.poll?.configured ?? false,
      active: this.poll?.active ?? false, locked: phase !== "ready" || this.retained.size >= capacity,
      error: this.fault ? "Remote 契约证据不一致；已停止接纳新操作。" : this.poll?.error ?? null,
      pending: this.pending ? { scope: this.pending.scope, action: this.pending.action, id: this.pending.id, unknown: this.pending.unknown } : null,
      receipts,
    };
  }

  fail(): void { if (!this.fault) { this.fault = true; this.epoch += 1; } }

  observe(value: unknown): void {
    const before = this.visibleScope();
    const next = nativePoll(value);
    if (!next || this.poll && this.poll.scope !== null && this.poll.scope === next.scope && next.revision < this.poll.revision
      && next.scope !== this.identityRevisionScope) { this.fail(); return; }
    if (this.poll?.closed && !next.closed) { this.fail(); return; }
    this.poll = next;
    for (const receipt of next.receipts) this.merge(receipt, "poll");
    this.resolveKnownPending();
    if (!this.pending || !identityActions.has(this.pending.action)) this.identityRevisionScope = null;
    if (this.visibleScope() !== before) this.epoch += 1;
  }

  begin(action: RemoteAction, expectedScope: string): RemoteRequest | null {
    const state = this.snapshot();
    if (state.locked || state.scope !== expectedScope || !actions.has(action)) return null;
    const request = { sequence: ++this.sequence, scope: expectedScope, action };
    this.pending = { ...request, id: null, unknown: false };
    if (identityActions.has(action)) { this.epoch += 1; this.identityRevisionScope = expectedScope; }
    return request;
  }

  complete(request: RemoteRequest, value: unknown): RemoteResult {
    const unknown: RemoteResult = { scope: request.scope, id: "", outcome: "unknown", message: "原操作结果未知；防重锁保留。" };
    if (this.pending?.sequence !== request.sequence) { this.fail(); return unknown; }
    const result = remoteResult(value, request.scope, request.action);
    if (!result) { this.pending.unknown = true; return unknown; }
    if (result.id) {
      this.pending.id = result.id;
      this.merge({ id: result.id, scope: request.scope, action: request.action, outcome: result.outcome, nextScope: result.nextScope ?? null }, "reply");
      const retained = this.retained.get(receiptKey(request.scope, result.id));
      if (this.fault || !retained) { this.pending.unknown = true; return unknown; }
    }
    if (result.outcome === "unknown") this.pending.unknown = true;
    else this.pending = null;
    this.resolveKnownPending();
    return result;
  }

  private merge(receipt: WireReceipt, source: "poll" | "reply" | "read"): void {
    const key = receiptKey(receipt.scope, receipt.id);
    const previous = this.retained.get(key);
    const foreign = [...this.retained.values()].some(item => item.id === receipt.id && item.scope !== receipt.scope);
    if (foreign || previous && previous.action !== receipt.action) { this.fail(); return; }
    if (previous && terminalRemoteOutcome(previous.outcome) && !terminalRemoteOutcome(receipt.outcome) && source === "reply") return;
    if (previous && (previous.nativeUnknown && terminalRemoteOutcome(receipt.outcome)
      || terminalRemoteOutcome(previous.outcome) && (receipt.outcome !== previous.outcome || receipt.nextScope !== previous.nextScope))) { this.fail(); return; }
    if (!previous && this.retained.size >= capacity) { this.fail(); return; }
    const outcome = previous?.outcome === "unknown" && !terminalRemoteOutcome(receipt.outcome) ? "unknown" : receipt.outcome;
    this.retained.set(key, { ...receipt, outcome, nativeUnknown: source === "poll" && receipt.outcome === "unknown" || previous?.nativeUnknown === true, acknowledgement: previous?.acknowledgement ?? "retained" });
  }

  private resolveKnownPending(): void {
    if (this.fault || !this.pending?.unknown || !this.pending.id) return;
    const receipt = this.retained.get(receiptKey(this.pending.scope, this.pending.id));
    if (receipt && terminalRemoteOutcome(receipt.outcome) && !receipt.nativeUnknown) this.pending = null;
  }

  receipt(scope: string, id: string): RemoteReceipt | null {
    const receipt = this.retained.get(receiptKey(scope, id));
    if (!receipt) return null;
    const { nativeUnknown, ...safe } = receipt;
    return { ...safe };
  }

  acceptReceiptRead(originalScope: string, id: string, value: unknown): RemoteResult | null {
    const previous = this.receipt(originalScope, id);
    if (!previous) return null;
    const result = remoteResult(value, originalScope, previous.action);
    if (!result || result.id !== id || result.value !== undefined) { this.fail(); return null; }
    this.merge({ id, scope: originalScope, action: previous.action, outcome: result.outcome, nextScope: result.nextScope ?? null }, "read");
    this.resolveKnownPending();
    return this.fault ? null : result;
  }

  consume(scope: string, id: string): boolean {
    const receipt = this.retained.get(receiptKey(scope, id));
    if (!receipt || !terminalRemoteOutcome(receipt.outcome) || receipt.acknowledgement !== "retained" || this.fault) return false;
    receipt.acknowledgement = "consumed";
    return true;
  }

  beginAcknowledgement(scope: string, id: string): RemoteAcknowledgement | null {
    const receipt = this.retained.get(receiptKey(scope, id));
    const expectedScope = this.visibleScope();
    if (!expectedScope || !receipt || this.fault || receipt.acknowledgement !== "consumed" || !terminalRemoteOutcome(receipt.outcome)) return null;
    receipt.acknowledgement = "pending";
    return { expectedScope, originalScope: scope, receiptId: id };
  }

  completeAcknowledgement(request: RemoteAcknowledgement, value: unknown): boolean {
    const key = receiptKey(request.originalScope, request.receiptId);
    const receipt = this.retained.get(key);
    if (!receipt || receipt.acknowledgement !== "pending") return false;
    const envelope = remoteObject(value);
    const answer = remoteObject(envelope?.value);
    if (this.fault || !envelope || !answer || envelope.scope !== request.expectedScope || answer.acknowledged !== true
      || Object.keys(envelope).some(key => !["scope", "value"].includes(key))
      || Object.keys(answer).some(key => key !== "acknowledged")) { receipt.acknowledgement = "unconfirmed"; return false; }
    this.retained.delete(key);
    return true;
  }

  stop(): void { this.stopped = true; this.epoch += 1; }
}

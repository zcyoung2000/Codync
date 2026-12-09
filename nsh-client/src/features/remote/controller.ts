import type { MutationMap, Overview, PairingOffer, Preview, ReadMap, RemoteResult, SSHConfig } from "./contract";
import type { RemoteSessionClient } from "./session-contract";
import { valueObject } from "./contract";
import { validCallback } from "./model";
import { permitted } from "./policy";

export type Intent<Action extends keyof MutationMap = keyof MutationMap> = {
  scope: string;
  action: Action;
  body: MutationMap[Action];
  label: string;
};
type Lock = { action: keyof MutationMap; label: string; receiptId: string | null; unknown: boolean; waiting?: boolean; acknowledgementUnconfirmed?: boolean };
type Ledger = { locks: Map<string, Lock>; listeners: Set<() => void> };
const ledgers = new WeakMap<RemoteSessionClient, Ledger>();

export class RemoteController {
  scope: string | null = null;
  view: Overview | null = null;
  config: SSHConfig | null = null;
  preview: Preview | null = null;
  offer: PairingOffer | null = null;
  browser: { attempt: string; url: string } | null = null;
  loading = false;
  detailLoading = false;
  error = "";
  detailError = "";
  notice = "";
  private alive = true;
  private request = 0;
  private detailRequest = 0;
  private revision = -1;
  private refreshQueued = false;
  private displayGeneration = 0;
  private ledger: Ledger;
  private listener: () => void;

  constructor(readonly client: RemoteSessionClient, private changed: () => void = () => {}) {
    let ledger = ledgers.get(client);
    if (!ledger) { ledger = { locks: new Map(), listeners: new Set() }; ledgers.set(client, ledger); }
    this.ledger = ledger;
    this.listener = () => { if (this.alive) this.changed(); };
    this.ledger.listeners.add(this.listener);
    this.observe();
  }

  observe(): boolean {
    const next = this.client.scope();
    if (!this.alive || next === this.scope) return false;
    this.scope = next;
    this.displayGeneration += 1;
    this.request += 1;
    this.detailRequest += 1;
    this.revision = -1;
    this.loading = false;
    this.refreshQueued = false;
    this.detailLoading = false;
    this.view = null;
    this.config = null;
    this.preview = null;
    this.offer = null;
    this.browser = null;
    this.error = "";
    this.detailError = "";
    this.notice = "";
    this.changed();
    return true;
  }

  blocked(): boolean { return this.scope === null || this.loading || this.ledger.locks.has(this.scope) || this.client.lifecycle().locked; }
  lock(): Lock | undefined {
    if (!this.scope) return undefined;
    const local = this.ledger.locks.get(this.scope);
    if (local) return local;
    const lifecycle = this.client.lifecycle();
    const receipt = lifecycle.receipts.find(row => row.scope === this.scope && (row.outcome === "unknown" || row.outcome === "queued" || row.outcome === "dispatched"));
    if (receipt) return { action: receipt.action, label: "原 Remote 操作", receiptId: receipt.id, unknown: receipt.outcome === "unknown", waiting: receipt.outcome === "queued" || receipt.outcome === "dispatched" };
    const pending = lifecycle.pending;
    if (pending?.scope === this.scope) return { action: pending.action, label: "原 Remote 操作", receiptId: pending.id, unknown: pending.unknown, waiting: !pending.unknown };
    return undefined;
  }

  private async acknowledgeTerminal(scope: string, id: string): Promise<boolean> {
    if (!this.client.consumeReceipt(scope, id)) return false;
    try { return await this.client.acknowledgeReceipt(scope, id); }
    catch { return false; }
  }

  private current(scope: string, request?: number): boolean {
    this.observe();
    return this.alive && scope === this.scope && (request === undefined || request === this.request);
  }

  async refresh(): Promise<void> {
    this.observe();
    const scope = this.scope;
    if (!this.alive || !scope) return;
    if (this.loading) { this.refreshQueued = true; return; }
    const request = ++this.request;
    this.loading = true;
    this.error = "";
    this.changed();
    try {
      const result = await this.client.readRemote("overview", { expectedScope: scope });
      if (!this.current(scope, request)) return;
      if (result.scope !== scope || !Number.isSafeInteger(result.value.revision) || result.value.revision < this.revision) throw new Error();
      this.revision = result.value.revision;
      this.view = result.value;
      if (this.browser && this.browser.attempt !== result.value.account.attempt) this.browser = null;
      if (this.offer && !result.value.managed.some(item => item.id === this.offer?.computerId && item.online)) this.offer = null;
    } catch {
      if (this.current(scope, request)) { this.view = null; this.offer = null; this.browser = null; this.preview = null; this.error = "无法读取远程连接状态，请刷新后重试。"; }
    } finally {
      if (this.current(scope, request)) {
        this.loading = false; this.changed();
        if (this.refreshQueued) { this.refreshQueued = false; void this.refresh(); }
      }
    }
  }

  async readDetail<Method extends "sshConfig" | "joinPreview" | "leavePreview">(method: Method, body: Omit<ReadMap[Method]["input"], "expectedScope">): Promise<void> {
    this.observe();
    const scope = this.scope;
    if (!this.alive || !scope || this.blocked()) return;
    const request = ++this.detailRequest;
    this.detailLoading = true;
    this.detailError = "";
    this.preview = null;
    this.changed();
    try {
      const result = await this.client.readRemote(method, { ...body, expectedScope: scope } as ReadMap[Method]["input"]);
      if (!this.current(scope) || request !== this.detailRequest) return;
      if (result.scope !== scope) throw new Error();
      if (method === "sshConfig") this.config = result.value as SSHConfig;
      else {
        const preview = result.value as Preview;
        if (!("computerId" in body) || typeof body.computerId !== "string" || !("revision" in body) || typeof body.revision !== "string") throw new Error();
        if (preview.computerId !== body.computerId || preview.computerRevision !== body.revision
          || preview.userId !== this.view?.account.user?.userId && !(method === "leavePreview" && preview.userId === null)
          || preview.expiresAt <= Date.now() || !preview.token) throw new Error();
        this.preview = preview;
      }
    } catch {
      if (this.current(scope) && request === this.detailRequest) this.detailError = "无法读取操作预览，请关闭后重新打开。";
    } finally {
      if (this.current(scope) && request === this.detailRequest) { this.detailLoading = false; this.changed(); }
    }
  }

  closeDetail(): void { this.detailRequest += 1; this.preview = null; this.detailError = ""; this.detailLoading = false; this.changed(); }

  intent<Action extends keyof MutationMap>(action: Action, body: MutationMap[Action], label: string): Intent<Action> | null {
    this.observe();
    return this.alive && this.scope && this.view && !this.blocked() && permitted(this.view, action, body) ? { scope: this.scope, action, body, label } : null;
  }

  async submit<Action extends keyof MutationMap>(intent: Intent<Action> | null): Promise<RemoteResult | null> {
    this.observe();
    if (!intent || !this.alive || !this.current(intent.scope) || this.blocked() || !this.view || !permitted(this.view, intent.action, intent.body)) return null;
    const lock: Lock = { action: intent.action, label: intent.label, receiptId: null, unknown: false };
    const displayGeneration = this.displayGeneration;
    this.ledger.locks.set(intent.scope, lock);
    this.emit();
    let result: RemoteResult;
    try { result = await this.client.mutateRemote(intent.action, { ...intent.body, expectedScope: intent.scope }, intent.label); }
    catch { result = { scope: intent.scope, id: "", outcome: "unknown", message: "" }; }
    if (!result || result.scope !== intent.scope || typeof result.id !== "string" || !["succeeded", "failed", "notSent", "unknown"].includes(result.outcome)
      || result.outcome !== "notSent" && !result.id) result = { scope: intent.scope, id: "", outcome: "unknown", message: "" };
    if (result.outcome === "unknown") { lock.unknown = true; lock.receiptId = result.id || null; }
    else if ((result.outcome === "succeeded" || result.outcome === "failed") && result.id) {
      lock.receiptId = result.id;
      if (await this.acknowledgeTerminal(intent.scope, result.id)) this.ledger.locks.delete(intent.scope);
      else lock.acknowledgementUnconfirmed = true;
    } else this.ledger.locks.delete(intent.scope);
    this.emit();
    if (!this.current(intent.scope)) {
      if (this.alive && result.outcome === "succeeded" && result.nextScope === this.scope) await this.refresh();
      return result;
    }
    this.notice = result.outcome === "succeeded" ? `${intent.label}已确认。`
      : result.outcome === "failed" ? `${intent.label}被拒绝，请核对当前状态。`
      : result.outcome === "notSent" ? `${intent.label}未发送。`
      : `${intent.label}结果未知；已保留防重锁，请核对回执。`;
    if (result.outcome === "succeeded") {
      const value = valueObject(result.value);
      if (intent.action === "beginSignIn" && typeof value.attempt === "string" && typeof value.url === "string") this.browser = { attempt: value.attempt, url: value.url };
      if (intent.action === "pairingOffer" && displayGeneration === this.displayGeneration) {
        const target = intent.body as MutationMap["pairingOffer"];
        if (value.computerId === target.computerId && typeof value.pairingUrl === "string" && typeof value.expiresAt === "number") {
          this.offer = { computerId: target.computerId, pairingUrl: value.pairingUrl, shortCode: typeof value.shortCode === "string" ? value.shortCode : null, expiresAt: value.expiresAt };
        }
      }
      if (intent.action === "cancelSignIn" || intent.action === "finishSignIn") this.browser = null;
      await this.refresh();
    }
    this.changed();
    return result;
  }

  takeBrowser(): { attempt: string; url: string } | null { const browser = this.browser; this.browser = null; return browser; }

  async receiveCallback(callback: string): Promise<void> {
    this.observe();
    const account = this.view?.account;
    if (!account?.attempt || !account.callbackScheme || account.phase !== "waitingForBrowser" || !validCallback(callback, account.callbackScheme)) return;
    await this.submit(this.intent("finishSignIn", { attempt: account.attempt, callback }, "完成登录"));
  }

  async reconcile(): Promise<void> {
    this.observe();
    const scope = this.scope;
    const lock = this.lock();
    if (!scope || !lock?.unknown || !lock.receiptId || this.detailLoading) return;
    this.detailLoading = true;
    this.changed();
    try {
      const answer = await this.client.readRemote("receipt", { expectedScope: scope, receiptId: lock.receiptId });
      const currentLock = this.lock();
      if (!this.current(scope) || !currentLock || currentLock.receiptId !== lock.receiptId || !currentLock.unknown) return;
      const result = answer.value;
      if (answer.scope !== scope || result.scope !== scope || result.id !== lock.receiptId || !["succeeded", "failed", "notSent"].includes(result.outcome)) {
        this.notice = "回执仍未确定，防重锁保留。";
      } else {
        if (await this.acknowledgeTerminal(scope, result.id)) {
          this.ledger.locks.delete(scope);
          this.notice = result.outcome === "succeeded" ? `${lock.label}已由原回执确认。` : `${lock.label}未成功，原回执已核对。`;
          this.emit();
          await this.refresh();
        } else {
          lock.unknown = false;
          lock.acknowledgementUnconfirmed = true;
          this.notice = "原回执已返回终态，但 native durable ACK 未确认；当前作用域保持锁定。";
        }
      }
    } catch { if (this.current(scope)) this.notice = "无法核对回执，防重锁保留。"; }
    finally { if (this.current(scope)) { this.detailLoading = false; this.changed(); } }
  }

  expire(now: number): void { if (this.offer && this.offer.expiresAt <= now) { this.offer = null; this.changed(); } }
  hideOffer(): void { this.displayGeneration += 1; this.offer = null; this.changed(); }
  private emit(): void { for (const listener of this.ledger.listeners) listener(); }
  dispose(): void { this.alive = false; this.request += 1; this.detailRequest += 1; this.offer = null; this.browser = null; this.preview = null; this.ledger.listeners.delete(this.listener); }
}

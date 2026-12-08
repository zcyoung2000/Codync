import type { FeatureClient, MutationResult } from "../contracts";
import { type FileDetail, type FileTarget, type MemoryContext, type MemoryView, type Note,
  type Section, type Setting, canRead, context, parseFile, parseMemory, selectionKey, settingValue } from "./model";
import type { InfoKind } from "./info";

export type SettingIntent = {
  context: MemoryContext;
  generation: number;
  field: Setting;
  previous: boolean;
  target: boolean;
};
export type Attempt = {
  token: number;
  intent: SettingIntent;
  outcome: "pending" | "unknown";
  receiptId: string | null;
};
export type UnlockIntent = { attempt: Attempt; context: MemoryContext; generation: number };
type Ledger = { attempts: Map<string, Attempt>; listeners: Set<() => void>; sequence: number };
const ledgers = new WeakMap<FeatureClient, Ledger>();

function ledgerFor(client: FeatureClient): Ledger {
  let ledger = ledgers.get(client);
  if (!ledger) {
    ledger = { attempts: new Map(), listeners: new Set(), sequence: 0 };
    ledgers.set(client, ledger);
  }
  return ledger;
}

function attemptKey(botId: string, field: Setting): string {
  return JSON.stringify([botId, field]);
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Memory 请求失败，请刷新后重试。";
}

export class MemoryController {
  current: MemoryContext;
  generation = 0;
  section: Section = "bot";
  view: MemoryView | null = null;
  loading = false;
  error = "";
  selected: FileTarget | null = null;
  detail: FileDetail | null = null;
  detailLoading = false;
  detailError = "";
  selectedVersion: number | null = null;
  info: InfoKind | null = null;
  notice = "";
  unlock: UnlockIntent | null = null;
  private alive = true;
  private listRequest = 0;
  private fileRequest = 0;
  private versionGeneration = 0;
  private revisionFloor: number | null = null;
  private ledger: Ledger;
  private listener: () => void;

  constructor(readonly client: FeatureClient, private changed: () => void = () => {}) {
    this.current = context(null, false, {});
    this.ledger = ledgerFor(client);
    this.listener = () => { if (this.alive) this.changed(); };
    this.ledger.listeners.add(this.listener);
  }

  snapshot(): MemoryContext {
    return context(this.client.botId(), this.client.online(), this.client.botConfig());
  }

  observe(next: MemoryContext): boolean {
    if (!this.alive) return false;
    const sameBot = this.current.botId === next.botId;
    const boundary = selectionKey(this.current) !== selectionKey(next);
    const higherRevision = next.memoryRev !== null
      && (this.revisionFloor === null || next.memoryRev > this.revisionFloor);
    if (!sameBot) this.revisionFloor = next.memoryRev;
    else if (next.memoryRev !== null) this.revisionFloor = Math.max(this.revisionFloor ?? 0, next.memoryRev);
    this.current = next;
    if (boundary || higherRevision) {
      this.generation += 1;
      this.listRequest += 1;
      this.loading = false;
      this.view = null;
      this.error = "";
      this.notice = "";
      this.info = null;
      this.unlock = null;
      this.closeFile(false);
      if (!sameBot) this.section = "bot";
      this.changed();
      return canRead(next);
    }
    return false;
  }

  sync(): boolean {
    const refresh = this.observe(this.snapshot());
    if (refresh) void this.refresh();
    return refresh;
  }

  async refresh(): Promise<void> {
    this.observe(this.snapshot());
    if (!this.alive || !canRead(this.current) || this.loading) return;
    const captured = this.current;
    const generation = this.generation;
    const request = ++this.listRequest;
    const floor = this.revisionFloor;
    this.loading = true;
    this.error = "";
    this.view = null;
    this.closeFile(false);
    this.changed();
    try {
      const result = await this.client.read("memory", { botId: captured.botId });
      if (!this.readIsCurrent(generation, request, false)) return;
      const view = parseMemory(result, captured.botId!);
      if ((floor !== null && view.memoryRev < floor)
        || (this.revisionFloor !== null && view.memoryRev < this.revisionFloor)) {
        throw new Error("Memory 结果早于当前修订号；请刷新后重试。");
      }
      this.revisionFloor = view.memoryRev;
      this.view = view;
      if (this.section === "project" && view.project === null) this.section = "bot";
    } catch (error) {
      if (this.readIsCurrent(generation, request, false)) this.error = errorMessage(error);
    } finally {
      if (this.readIsCurrent(generation, request, false)) {
        this.loading = false;
        this.changed();
      }
    }
  }

  private readIsCurrent(generation: number, request: number, file: boolean): boolean {
    if (!this.alive) return false;
    this.sync();
    return canRead(this.current) && generation === this.generation
      && request === (file ? this.fileRequest : this.listRequest);
  }

  chooseSection(section: Section): void {
    this.sync();
    this.section = section;
    this.info = null;
    this.unlock = null;
    this.closeFile(false);
    this.changed();
    if (section === "project") void this.refresh();
  }

  async openNote(note: Note, shared: boolean): Promise<void> {
    this.sync();
    if (!this.alive || !canRead(this.current) || !this.view || this.loading || note.deleted) return;
    const listed = (shared ? this.view.files?.yours.files : this.view.files?.bot.files)
      ?.find(item => item.name === note.name && item.version === note.version && item.hash === note.hash && !item.deleted);
    if (!listed || shared !== (this.section === "shared")) return;
    const target: FileTarget = {
      botId: this.current.botId!, shared, name: listed.name, version: listed.version,
      hash: listed.hash, memoryRev: this.view.memoryRev,
    };
    this.selected = target;
    this.detail = null;
    this.selectedVersion = null;
    this.detailError = "";
    this.detailLoading = true;
    const request = ++this.fileRequest;
    const generation = this.generation;
    const versionGeneration = ++this.versionGeneration;
    this.changed();
    try {
      const value = await this.client.read("memoryFile", { botId: target.botId, shared, file: target.name });
      if (!this.readIsCurrent(generation, request, true) || this.selected !== target
        || this.versionGeneration !== versionGeneration || this.view?.memoryRev !== target.memoryRev) return;
      this.detail = parseFile(value, target);
    } catch (error) {
      if (this.readIsCurrent(generation, request, true) && this.selected === target) this.detailError = errorMessage(error);
    } finally {
      if (this.readIsCurrent(generation, request, true) && this.selected === target) {
        this.detailLoading = false;
        this.changed();
      }
    }
  }

  retryNote(): void {
    const target = this.selected;
    const note = (target?.shared ? this.view?.files?.yours.files : this.view?.files?.bot.files)
      ?.find(note => note.name === target?.name);
    if (note && target) void this.openNote(note, target.shared);
  }

  closeFile(emit = true): void {
    this.fileRequest += 1;
    this.versionGeneration += 1;
    this.selected = null;
    this.detail = null;
    this.detailLoading = false;
    this.detailError = "";
    this.selectedVersion = null;
    if (emit) this.changed();
  }

  chooseVersion(id: number | null): void {
    if (id !== null && !this.detail?.versions.some(version => version.id === id)) return;
    this.versionGeneration += 1;
    this.selectedVersion = id;
    this.changed();
  }

  showInfo(info: InfoKind | null): void {
    this.info = info;
    this.changed();
  }

  attempt(field: Setting): Attempt | undefined {
    return this.current.botId ? this.ledger.attempts.get(attemptKey(this.current.botId, field)) : undefined;
  }

  intent(field: Setting): SettingIntent | null {
    if (!this.alive || !canRead(this.current) || this.attempt(field)) return null;
    const previous = settingValue(this.current, field);
    return previous === null ? null : {
      context: this.current, generation: this.generation, field, previous, target: !previous,
    };
  }

  async submit(intent: SettingIntent): Promise<void> {
    this.sync();
    if (!this.alive || !canRead(this.current) || intent.generation !== this.generation
      || selectionKey(intent.context) !== selectionKey(this.current)
      || settingValue(this.current, intent.field) !== intent.previous || intent.target === intent.previous) {
      this.setNotice("Bot、能力或设置已变化；未发送，请核对当前面板。");
      return;
    }
    const key = attemptKey(this.current.botId!, intent.field);
    if (this.ledger.attempts.has(key) || this.ledger.attempts.size >= 32) {
      this.setNotice("已有待确认的 Memory 设置；本次未重复发送。");
      return;
    }
    const attempt: Attempt = { token: ++this.ledger.sequence, intent, outcome: "pending", receiptId: null };
    this.ledger.attempts.set(key, attempt);
    this.emitLedger();
    this.setNotice("正在等待 Host 确认；显示值仍以 Host 为准。");
    let result: MutationResult;
    try {
      result = await this.client.mutate("updateBot", { id: intent.context.botId, [intent.field]: intent.target },
        intent.field === "sharedMemory" ? "Memory 共享记忆设置" : "Memory Harness 记忆设置");
    } catch {
      result = { id: "", outcome: "unknown", message: "设置请求未取得可靠回执。" };
    }
    if (!result || typeof result !== "object") result = { id: "", outcome: "unknown", message: "设置回执格式无效。" };
    if (this.ledger.attempts.get(key) !== attempt) return;
    const known = result.outcome === "notSent" || typeof result.id === "string" && result.id.length > 0
      && ["succeeded", "failed"].includes(result.outcome);
    if (known) this.ledger.attempts.delete(key);
    else this.ledger.attempts.set(key, { ...attempt, outcome: "unknown", receiptId: typeof result.id === "string" ? result.id : null });
    this.emitLedger();
    if (!this.alive) return;
    this.sync();
    if (this.generation !== intent.generation || selectionKey(this.current) !== selectionKey(intent.context)) return;
    const notice = !known ? "设置结果未知；没有自动重发，防重锁仍保留。请先核对 Host 当前设置。"
      : result.outcome === "succeeded" ? "Host 已确认设置请求；显示值以 Host 当前同步状态为准。"
      : result.outcome === "notSent" ? "设置请求未发送；请检查连接后手动操作。"
      : "Host 拒绝此设置；请核对能力后手动操作。";
    this.setNotice(notice);
    this.client.notify(notice);
    if (known && result.outcome === "succeeded") await this.refresh();
  }

  requestUnlock(field: Setting): void {
    this.sync();
    const attempt = this.attempt(field);
    if (!this.alive || !canRead(this.current) || attempt?.outcome !== "unknown"
      || settingValue(this.current, field) === null) return;
    this.unlock = { attempt, context: this.current, generation: this.generation };
    this.changed();
  }

  confirmUnlock(): void {
    const confirmation = this.unlock;
    this.sync();
    if (!confirmation || !this.alive || !canRead(this.current)
      || confirmation.generation !== this.generation
      || selectionKey(confirmation.context) !== selectionKey(this.current)) return;
    const key = attemptKey(this.current.botId!, confirmation.attempt.intent.field);
    if (this.ledger.attempts.get(key) !== confirmation.attempt || confirmation.attempt.outcome !== "unknown") return;
    this.ledger.attempts.delete(key);
    this.unlock = null;
    this.setNotice("已按你的确认解除本机防重锁；这不证明原请求成功，也没有重发请求。");
    this.emitLedger();
  }

  cancelUnlock(): void {
    this.unlock = null;
    this.changed();
  }

  private setNotice(message: string): void {
    if (!this.alive) return;
    this.notice = message;
    this.changed();
  }

  private emitLedger(): void {
    for (const listener of this.ledger.listeners) listener();
  }

  dispose(): void {
    this.alive = false;
    this.generation += 1;
    this.listRequest += 1;
    this.fileRequest += 1;
    this.ledger.listeners.delete(this.listener);
  }
}

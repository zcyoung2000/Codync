import type { FeatureClient, JsonObject } from "../contracts";
import { readDocument, readFileBytes, readPicture, type Document } from "./io";
import {
  EventCursor, MAX_ITEMS, canSaveBotFile, isImage, parseList, renameBody, sameArtifact, sameContent, sameFile,
  type Artifact, type CardIntent, type EventWindow, type FileItem, type Filter, type Item,
} from "./model";
import { acquire, attach, mutationChanged, renameLocks, sendLocks, sendPort, type RenameLock, type SendLock } from "./ports";

type Draft = { base: string; value: string; conflict: boolean };
export type ImageState = { target: FileItem; url: string; width: number; height: number; request: number; decoded: boolean; large: boolean; zoom: number };
export type FileState = { target: FileItem; text: string | null };
export type ArtifactSaveState = { requestId: string; generation: string; artifactId: string; phase: "pending" | "cancelRequested" };
export type ArtifactOpenState = { requestId: string; generation: string; artifactId: string; phase: "pending" | "cancelRequested" };
export type BotFileSaveState = { requestId: string; generation: string; target: FileItem; phase: "pending" | "cancelRequested" };
export type LibraryState = {
  botId: string | null; online: boolean; items: Item[]; loaded: boolean; busy: string | null; filter: Filter;
  selected: Artifact | null; wanted: string | null; document: Document | null; title: string; conflict: boolean;
  image: ImageState | null; file: FileState | null; error: string | null; notice: string; composer: string;
  artifactSave: ArtifactSaveState | null; artifactOpen: ArtifactOpenState | null; botFileSave: BotFileSaveState | null;
};

function empty(): LibraryState {
  return { botId: null, online: false, items: [], loaded: false, busy: null, filter: "all", selected: null, wanted: null, document: null, title: "", conflict: false, image: null, file: null, error: null, notice: "", composer: "", artifactSave: null, artifactOpen: null, botFileSave: null };
}

export class LibraryStore {
  state = empty();
  private epoch = 0;
  private request = 0;
  private running = false;
  private disposed = false;
  private needsList = false;
  private needsRead = false;
  private asset: FileItem | null = null;
  private intent: CardIntent | null = null;
  private cursor = new EventCursor();
  private versions = new Map<string, Artifact>();
  private drafts = new Map<string, Draft>();
  private detach: () => void;

  constructor(readonly client: FeatureClient, private changed: () => void) {
    this.state = { ...this.state, botId: client.botId(), online: client.online() };
    this.needsList = !!this.state.botId && this.state.online;
    this.detach = attach(client, {
      events: frame => this.events(frame), invalid: message => this.invalid(message),
      open: intent => this.openCard(intent), change: () => this.syncComposer(),
    });
    this.schedule();
  }

  private emit(): void { if (!this.disposed) this.changed(); }
  private patch(value: Partial<LibraryState>): void { this.state = { ...this.state, ...value }; this.emit(); }
  private currentArtifactSave(): ArtifactSaveState | null { return this.state.artifactSave; }
  private currentArtifactOpen(): ArtifactOpenState | null { return this.state.artifactOpen; }
  private currentBotFileSave(): BotFileSaveState | null { return this.state.botFileSave; }
  private key(artifact: Artifact): string { return `${artifact.botId}/artifact/${artifact.id}`; }
  private draft(key: string): string {
    try { return sendPort(this.client)?.draft(key) ?? ""; }
    catch { return ""; }
  }
  private syncComposer(): void {
    if (this.state.selected && sendPort(this.client)) this.patch({ composer: this.draft(this.key(this.state.selected)) });
    else this.emit();
  }
  private current(epoch = this.epoch): boolean {
    return !this.disposed && epoch === this.epoch && this.state.online && this.client.online() && !!this.state.botId && this.state.botId === this.client.botId();
  }

  scope(): number { return this.epoch; }
  workspace(botId: string, artifactId: string, epoch: number): boolean {
    return this.current(epoch) && this.state.selected?.id === artifactId && this.state.selected.botId === botId;
  }

  context(botId: string | null, online: boolean): void {
    if (this.state.botId === botId && this.state.online === online) return;
    this.cancelArtifactSave(); this.cancelArtifactOpen(); this.cancelBotFileSave();
    this.epoch++; this.request++;
    this.clearImage(); this.versions.clear(); this.cursor = new EventCursor(); this.intent = null; this.asset = null;
    this.state = { ...empty(), botId, online, busy: this.running ? "正在结束旧请求…" : null };
    this.needsList = !!botId && online; this.needsRead = false;
    this.emit(); this.schedule();
  }

  dispose(): void {
    this.cancelArtifactSave(); this.cancelArtifactOpen(); this.cancelBotFileSave();
    this.disposed = true; this.epoch++; this.request++; this.needsList = false; this.needsRead = false;
    this.state = { ...this.state, artifactSave: null, artifactOpen: null, botFileSave: null };
    this.clearImage(); this.detach();
  }

  filter(filter: Filter): void { this.patch({ filter }); }

  refresh(): void {
    if (!this.current()) return;
    this.invalidate(); this.patch({ error: null }); this.schedule();
  }

  private clearImage(): void {
    if (this.state.image) URL.revokeObjectURL(this.state.image.url);
    this.state = { ...this.state, image: null };
  }

  private invalidate(): void {
    this.cancelArtifactSave(); this.cancelArtifactOpen(); this.cancelBotFileSave();
    this.request++; this.needsList = true; this.needsRead = false; this.asset = null;
    this.clearImage(); this.patch({ loaded: false, document: null, file: null });
  }

  invalid(message: string): void {
    if (!this.current()) return;
    this.epoch++; this.versions.clear(); this.invalidate(); this.patch({ error: message }); this.schedule();
  }

  events(frame: EventWindow): void {
    if (!this.current() || !this.state.botId) return;
    try {
      const changes = this.cursor.consume(frame, this.state.botId);
      if (changes.reset) { this.epoch++; this.versions.clear(); this.invalidate(); }
      for (const artifact of changes.artifacts) this.observe(artifact);
    } catch { this.epoch++; this.versions.clear(); this.invalidate(); this.patch({ error: "Library 事件丢失或版本冲突；正在重读当前列表" }); }
    this.schedule();
  }

  private observe(artifact: Artifact): void {
    const previous = this.versions.get(artifact.id);
    if (previous && previous.rev > artifact.rev) return;
    if (previous && previous.rev === artifact.rev && !sameArtifact(previous, artifact)) throw new Error("同一 Artifact 版本冲突");
    if (!previous && this.versions.size >= MAX_ITEMS) throw new Error("Artifact 事件容量超限");
    this.versions.set(artifact.id, artifact);
    const items = this.state.items.filter(item => item.kind !== "artifact" || item.artifact.id !== artifact.id);
    if (items.length >= MAX_ITEMS) throw new Error("Library 列表容量超限");
    items.push({ kind: "artifact", key: `artifact:${artifact.id}`, at: artifact.updatedAt, artifact });
    items.sort((left, right) => right.at - left.at);
    this.patch({ items });
    if (this.state.selected?.id === artifact.id) this.select(artifact);
  }

  private accept(items: Item[]): void {
    const merged = new Map(items.map(item => [item.key, item]));
    for (const artifact of this.versions.values()) {
      const existing = merged.get(`artifact:${artifact.id}`);
      if (existing?.kind === "artifact" && existing.artifact.rev === artifact.rev && !sameArtifact(existing.artifact, artifact)) throw new Error("列表与事件版本冲突");
      if (!existing || existing.kind === "artifact" && existing.artifact.rev < artifact.rev) merged.set(`artifact:${artifact.id}`, { kind: "artifact", key: `artifact:${artifact.id}`, at: artifact.updatedAt, artifact });
    }
    if (merged.size > MAX_ITEMS) throw new Error("合并 Library 超过预算");
    const current = [...merged.values()].sort((left, right) => right.at - left.at || left.key.localeCompare(right.key));
    for (const item of current) if (item.kind === "artifact") this.versions.set(item.artifact.id, item.artifact);
    this.patch({ items: current, loaded: true });
    const wanted = this.intent?.artifactId ?? this.state.wanted ?? this.state.selected?.id;
    if (!wanted) return;
    const item = current.find(item => item.kind === "artifact" && item.artifact.id === wanted);
    if (!item || item.kind !== "artifact") {
      this.intent = null; this.patch({ selected: null, document: null, error: "此产物不在当前 Bot Library 中" }); return;
    }
    if (this.intent && item.artifact.updatedAt < this.intent.updatedAt) throw new Error("Library 尚未包含卡片指示的版本；请刷新");
    this.intent = null; this.select(item.artifact);
  }

  openCard(intent: CardIntent): void {
    this.context(this.client.botId(), this.client.online());
    if (!this.current() || intent.botId !== this.state.botId) return;
    this.closeArtifact(); this.closeFile(); this.intent = intent;
    this.patch({ wanted: intent.artifactId }); this.invalidate(); this.schedule();
  }

  open(artifact: Artifact): void {
    if (!this.current() || !this.state.loaded || !this.state.items.some(item => item.kind === "artifact" && sameArtifact(item.artifact, artifact))) return;
    this.closeFile(); this.intent = null; this.patch({ wanted: artifact.id, error: null }); this.select(artifact); this.schedule();
  }

  private select(artifact: Artifact): void {
    if (this.state.artifactSave && (!this.state.selected || !sameArtifact(this.state.selected, artifact))) this.cancelArtifactSave();
    if (this.state.artifactOpen && (!this.state.selected || !sameArtifact(this.state.selected, artifact))) this.cancelArtifactOpen();
    const key = this.key(artifact);
    let draft = this.drafts.get(key);
    if (!draft) {
      if (this.drafts.size >= 64) {
        const clean = [...this.drafts].find(([, value]) => value.value === value.base);
        if (!clean) throw new Error("已保留 64 项标题草稿；请先保存或取消草稿");
        this.drafts.delete(clean[0]);
      }
      draft = { base: artifact.title, value: artifact.title, conflict: false };
    } else if (draft.value === draft.base) draft = { base: artifact.title, value: artifact.title, conflict: false };
    else draft = { ...draft, base: artifact.title, conflict: draft.conflict || draft.base !== artifact.title };
    this.drafts.set(key, draft);
    let document = this.state.document;
    if (!document || !sameContent(document.artifact, artifact)) { document = null; this.request++; }
    else document = { ...document, artifact };
    const same = this.state.selected?.id === artifact.id && this.state.selected.botId === artifact.botId;
    this.needsRead = !document;
    this.patch({ selected: artifact, wanted: artifact.id, document, title: draft.value, conflict: draft.conflict,
      composer: same ? this.state.composer : this.draft(key) });
  }

  title(value: string): void {
    if (!this.state.selected || this.renameLock()?.outcome === "pending") return;
    const key = this.key(this.state.selected);
    const draft = this.drafts.get(key);
    if (!draft) return;
    this.drafts.set(key, { ...draft, value: value.slice(0, 201) }); this.patch({ title: value.slice(0, 201) });
  }

  cancelTitle(): void {
    const artifact = this.state.selected;
    if (!artifact || this.renameLock()?.outcome === "pending") return;
    this.drafts.delete(this.key(artifact)); this.select(artifact);
  }

  closeArtifact(): void {
    this.cancelArtifactSave(); this.cancelArtifactOpen();
    this.request++; this.intent = null; this.needsRead = false;
    this.patch({ selected: null, wanted: null, document: null, title: "", conflict: false, composer: "", artifactSave: null, artifactOpen: null });
  }

  async saveArtifact(): Promise<void> {
    const artifact = this.state.selected;
    const epoch = this.epoch;
    const generation = this.client.context?.()?.generation;
    if (!artifact || !generation || !this.workspace(artifact.botId, artifact.id, this.epoch) || !this.state.loaded || !this.client.saveArtifact
      || this.state.artifactSave) return;
    const requestId = crypto.randomUUID();
    const pending = { requestId, generation, artifactId: artifact.id, phase: "pending" as const };
    this.patch({ artifactSave: pending, error: null, notice: "正在验证最新 Artifact 并等待系统保存位置…" });
    try {
      const result = await this.client.saveArtifact(requestId, artifact as unknown as JsonObject);
      const active = this.currentArtifactSave();
      if (!active || active.requestId !== requestId) return;
      if (!this.workspace(artifact.botId, artifact.id, epoch) || !this.state.selected || !sameArtifact(this.state.selected, artifact)) { this.patch({ artifactSave: null }); return; }
      if (result.outcome === "saved") {
        this.patch({ notice: `Artifact 已保存为 ${String(result.fileName ?? "HTML 文件")}。`, artifactSave: null });
      } else if (result.outcome === "cancelled") {
        this.patch({ notice: result.reason === "userCancelled" ? "已取消 Artifact 保存；没有创建文件。" : "保存已取消；没有提交文件。", artifactSave: null });
      } else {
        const error = result.error && typeof result.error === "object" ? result.error as Record<string, unknown> : {};
        this.patch({ error: typeof error.message === "string" ? error.message : "Artifact 保存失败；没有报告保存成功。", artifactSave: null });
      }
    } catch (error) {
      if (this.currentArtifactSave()?.requestId === requestId) this.patch({ ...(this.workspace(artifact.botId, artifact.id, epoch) ? { error: error instanceof Error ? error.message : "Artifact 保存失败；没有自动重试。" } : {}), artifactSave: null });
    }
  }

  cancelArtifactSave(): void {
    const save = this.state.artifactSave;
    if (!save) return;
    if (this.client.cancelArtifactSave?.(save.requestId, save.generation)) {
      this.patch({ artifactSave: { ...save, phase: "cancelRequested" }, notice: "已请求取消；系统保存面板无法由应用强制关闭，请在系统面板中取消。" });
    }
  }

  async openArtifactInBrowser(): Promise<void> {
    const artifact = this.state.selected;
    const epoch = this.epoch;
    const generation = this.client.context?.()?.generation;
    if (!artifact || !generation || !this.workspace(artifact.botId, artifact.id, this.epoch) || !this.state.loaded
      || !this.client.openArtifactInBrowser || this.state.artifactOpen) return;
    const requestId = crypto.randomUUID();
    this.patch({ artifactOpen: { requestId, generation, artifactId: artifact.id, phase: "pending" }, error: null,
      notice: "正在验证当前 Artifact 并请求系统默认应用打开…" });
    try {
      const result = await this.client.openArtifactInBrowser(requestId, artifact as unknown as JsonObject);
      const active = this.currentArtifactOpen();
      if (!active || active.requestId !== requestId) return;
      if (!this.workspace(artifact.botId, artifact.id, epoch) || !this.state.selected || !sameArtifact(this.state.selected, artifact)) { this.patch({ artifactOpen: null }); return; }
      const target = result.target && typeof result.target === "object" ? result.target as Record<string, unknown> : {};
      if (result.outcome === "opened" && target.botId === artifact.botId && target.artifactId === artifact.id
        && target.size === artifact.size && target.sha256 === artifact.sha256) {
        this.patch({ notice: "系统已接受打开请求；不代表浏览器已启动或页面已加载。", artifactOpen: null });
      } else if (result.outcome === "cancelled") {
        this.patch({ notice: "已取消打开 Artifact。", artifactOpen: null });
      } else {
        const error = result.error && typeof result.error === "object" ? result.error as Record<string, unknown> : {};
        this.patch({ error: result.outcome === "opened" ? "Artifact 打开目标回执不匹配；未自动重试。"
          : typeof error.message === "string" ? error.message : "系统未确认 Artifact 打开；未自动重试。", artifactOpen: null });
      }
    } catch (error) {
      if (this.currentArtifactOpen()?.requestId === requestId) this.patch({ ...(this.workspace(artifact.botId, artifact.id, epoch) ? { error: error instanceof Error ? error.message : "Artifact 打开结果未确认；未自动重试。" } : {}), artifactOpen: null });
    }
  }

  cancelArtifactOpen(): void {
    const opening = this.state.artifactOpen;
    if (!opening) return;
    if (this.client.cancelArtifactOpen?.(opening.requestId, opening.generation)) {
      this.patch({ artifactOpen: { ...opening, phase: "cancelRequested" }, notice: "已请求取消 Artifact 打开；若系统已接收请求则无法撤回。" });
    }
  }

  async saveBotFile(target: FileItem): Promise<void> {
    if (!this.current() || !this.state.loaded || !canSaveBotFile(target)
      || !this.state.items.some(item => item.kind === "file" && sameFile(item, target))
      || !this.client.saveBotFile || this.state.botFileSave) return;
    const epoch = this.epoch;
    const generation = this.client.context?.()?.generation;
    if (!generation || this.client.context?.()?.mainChat !== true) { this.patch({ error: "仅当前 Bot 主聊天的 Library 文件可保存。" }); return; }
    const requestId = crypto.randomUUID();
    const pending = { requestId, generation, target, phase: "pending" as const };
    this.patch({ botFileSave: pending, error: null, notice: `正在验证 ${target.name} 并等待系统保存位置…` });
    try {
      const result = await this.client.saveBotFile(requestId, { id: target.id, botId: target.botId, entryId: target.entryId,
        name: target.name, size: target.size, sha256: target.sha256 });
      const active = this.currentBotFileSave();
      if (!active || active.requestId !== requestId) return;
      if (!this.current(epoch) || !this.state.items.some(item => item.kind === "file" && sameFile(item, target))) {
        this.patch({ botFileSave: null }); return;
      }
      const receiptTarget = result.target && typeof result.target === "object" ? result.target as Record<string, unknown> : {};
      const exactTarget = receiptTarget.botId === target.botId && receiptTarget.entryId === target.entryId
        && receiptTarget.fileId === target.id && receiptTarget.name === target.name && receiptTarget.size === target.size
        && receiptTarget.sha256 === target.sha256;
      if (result.outcome === "saved" && exactTarget) {
        this.patch({ notice: `Bot 文件“${target.name}”已完整校验并保存。`, botFileSave: null });
      } else if (result.outcome === "cancelled") {
        this.patch({ notice: result.reason === "userCancelled" ? "已取消文件保存；没有创建目标文件。" : "文件保存已取消；没有提交目标文件。", botFileSave: null });
      } else {
        const error = result.error && typeof result.error === "object" ? result.error as Record<string, unknown> : {};
        this.patch({ error: result.outcome === "saved" ? "保存回执目标不匹配；实际结果未确认，不会自动重试。"
          : typeof error.message === "string" ? error.message : "Bot 文件保存失败；未报告保存成功。", botFileSave: null });
      }
    } catch (error) {
      if (this.currentBotFileSave()?.requestId === requestId) this.patch({ ...(this.current(epoch) ? { error: error instanceof Error ? error.message : "文件保存结果未确认；不会自动重试。" } : {}), botFileSave: null });
    }
  }

  cancelBotFileSave(): void {
    const saving = this.state.botFileSave;
    if (!saving) return;
    if (this.client.cancelBotFileSave?.(saving.requestId, saving.generation)) {
      this.patch({ botFileSave: { ...saving, phase: "cancelRequested" }, notice: "已请求取消文件保存；系统对话框无法由应用强制关闭。" });
    }
  }

  preview(target: FileItem): void {
    if (!this.current() || !this.state.loaded || !this.state.items.some(item => item.kind !== "artifact" && sameFile(item, target))) return;
    this.request++; this.clearImage(); this.asset = target;
    this.patch({ file: null, error: null }); this.schedule();
  }

  closeFile(): void { this.request++; this.asset = null; this.clearImage(); this.patch({ file: null }); }
  enlarge(open: boolean): void { if (this.state.image) this.patch({ image: { ...this.state.image, large: open } }); }
  zoom(change: number): void { if (this.state.image) this.patch({ image: { ...this.state.image, zoom: Math.max(1, Math.min(4, this.state.image.zoom + change)) } }); }
  imageScale(url: string, request: number, scale: number): void {
    const image = this.state.image;
    if (!image || image.url !== url || image.request !== request || !Number.isFinite(scale)) return;
    const zoom = Math.max(1, Math.min(4, scale));
    if (Math.abs(zoom - image.zoom) > 0.01) this.patch({ image: { ...image, zoom } });
  }
  decoded(url: string, request: number, width: number, height: number): void {
    const image = this.state.image;
    if (!this.current() || !image || image.url !== url || image.request !== request) return;
    if (width !== image.width || height !== image.height || width * height > 32_000_000) { this.closeFile(); this.patch({ error: "原生图片解码尺寸与预检不一致" }); }
    else this.patch({ image: { ...image, decoded: true } });
  }
  imageError(url: string, request: number): void {
    if (this.state.image?.url !== url || this.state.image.request !== request) return;
    this.closeFile(); this.patch({ error: "原生图片解码失败" });
  }

  private schedule(): void { if (!this.running && this.current() && (this.needsList || this.needsRead || this.asset)) void this.pump(); }

  private async pump(): Promise<void> {
    const release = acquire(this.client);
    if (!release) { this.needsList = false; this.needsRead = false; this.asset = null; this.patch({ error: "上一个 Library 请求尚未结束；结束后请手动刷新" }); return; }
    this.running = true;
    try {
      while (this.current() && (this.needsList || this.needsRead || this.asset)) {
        const epoch = this.epoch;
        const request = this.request;
        const botId = this.state.botId!;
        const current = () => this.current(epoch) && this.request === request;
        try {
          if (this.needsList) {
            this.needsList = false; this.patch({ busy: "读取 Library…" });
            const items = parseList(await this.client.read("library", { botId }), botId);
            if (current() && !this.needsList) this.accept(items);
          } else if (this.asset) {
            const target = this.asset; this.asset = null;
            this.patch({ busy: "读取文件…" });
            if (isImage(target)) {
              const picture = await readPicture(this.client, target, current);
              if (current()) {
                this.clearImage();
                const url = URL.createObjectURL(new Blob([picture.bytes], { type: picture.mime }));
                this.patch({ image: { target, url, width: picture.width, height: picture.height, request, decoded: false, large: false, zoom: 1 } });
              }
            } else {
              const bytes = await readFileBytes(this.client, target, current);
              if (current()) {
                const text = /\.(txt|md|json|csv|log|html?|css|js|ts|rs|py)$/i.test(target.name) ? new TextDecoder().decode(bytes.subarray(0, 24000)).replace(/\u0000/g, "�") : null;
                this.patch({ file: { target, text }, notice: "Bot 文件已完整读取并通过 SHA-256；尚未保存到磁盘" });
              }
            }
          } else {
            this.needsRead = false;
            const artifact = this.state.selected;
            if (!artifact) continue;
            this.patch({ busy: "读取当前产物…" });
            const document = await readDocument(this.client, artifact, () => current() && !!this.state.selected && sameArtifact(this.state.selected, artifact));
            if (current() && this.state.selected && sameArtifact(this.state.selected, artifact)) this.patch({ document, notice: "当前产物身份、完整长度及 SHA-256 已校验" });
          }
        } catch (error) {
          if (current()) this.patch({ error: error instanceof Error ? error.message : "Library 读取失败；未自动重试" });
        }
      }
    } finally {
      this.running = false; release();
      if (!this.disposed) this.patch({ busy: null });
    }
  }

  renameLock(): RenameLock | null { return this.state.selected ? renameLocks(this.client).get(this.key(this.state.selected)) ?? null : null; }
  sendLock(): SendLock | null { return this.state.selected ? sendLocks(this.client).get(this.key(this.state.selected)) ?? null : null; }
  hasComposer(): boolean { return !!sendPort(this.client) && !!this.state.selected?.entryId; }

  async rename(): Promise<void> {
    const artifact = this.state.selected;
    if (!artifact || !this.current() || !this.state.loaded || this.running || this.renameLock()) return;
    const locks = renameLocks(this.client);
    if (locks.size >= 64) { this.patch({ error: "未确认标题操作已达上限；请先核对" }); return; }
    let body;
    try { body = renameBody(artifact, this.state.title); } catch (error) { this.patch({ error: String(error) }); return; }
    if (body.title === artifact.title) return;
    const release = acquire(this.client);
    if (!release) { this.patch({ error: "已有 Library 请求；未发送标题操作" }); return; }
    const key = this.key(artifact); const epoch = this.epoch; const title = String(body.title);
    locks.set(key, { id: "", outcome: "pending", baseline: artifact, title, message: "正在保存标题…" });
    this.running = true; this.patch({ busy: "保存标题…", error: null });
    let sent = false;
    try {
      const before = parseList(await this.client.read("library", { botId: artifact.botId }), artifact.botId);
      if (!this.current(epoch) || !this.state.selected || !sameArtifact(this.state.selected, artifact)
        || !before.some(item => item.kind === "artifact" && sameArtifact(item.artifact, artifact))) throw new Error("产物已更新；标题未发送，请刷新核对");
      sent = true;
      const result = await this.client.mutate("renameArtifact", body, "修改 Artifact 标题");
      if (result.outcome === "unknown") locks.set(key, { id: result.id, outcome: "unknown", baseline: artifact, title, message: result.message });
      else locks.delete(key);
      if (result.outcome === "succeeded") {
        const draft = this.drafts.get(key);
        if (draft?.value === title) this.drafts.set(key, { base: title, value: title, conflict: false });
      }
      if (this.current(epoch)) {
        if (result.outcome === "succeeded") { this.patch({ notice: result.message }); this.invalidate(); }
        else if (this.state.selected?.id === artifact.id) this.patch({ error: result.message });
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : "标题结果未确认";
      if (sent) locks.set(key, { id: "", outcome: "unknown", baseline: artifact, title, message });
      else locks.delete(key);
      if (this.current(epoch)) this.patch({ error: message });
    } finally {
      this.running = false; release(); mutationChanged(this.client);
      if (!this.disposed) { this.patch({ busy: null }); this.schedule(); }
    }
  }

  async reconcileRename(): Promise<void> {
    const artifact = this.state.selected; const lock = this.renameLock();
    if (!artifact || !lock || lock.outcome !== "unknown" || !this.current() || this.running) return;
    const release = acquire(this.client); if (!release) return;
    this.running = true; const epoch = this.epoch; const key = this.key(artifact);
    this.patch({ busy: "核对当前标题…", error: null });
    try {
      const items = parseList(await this.client.read("library", { botId: artifact.botId }), artifact.botId);
      if (!this.current(epoch) || this.state.selected?.id !== artifact.id) return;
      const current = items.find(item => item.kind === "artifact" && item.artifact.id === artifact.id);
      if (!current || current.kind !== "artifact") throw new Error("当前列表不含此产物；结果仍未确认");
      const observed = current.artifact;
      this.accept(items);
      renameLocks(this.client).set(key, { ...lock, observed, message: `当前标题为「${observed.title}」。这不能证明上次操作的最终结果。` });
    } catch (error) { if (this.current(epoch)) this.patch({ error: String(error) }); }
    finally { this.running = false; release(); mutationChanged(this.client); if (!this.disposed) { this.patch({ busy: null }); this.schedule(); } }
  }

  acknowledgeRename(): void {
    const artifact = this.state.selected; const lock = this.renameLock();
    if (!artifact || !lock?.observed || !sameArtifact(artifact, lock.observed) || !this.current()) return;
    renameLocks(this.client).delete(this.key(artifact)); mutationChanged(this.client);
    this.patch({ notice: "已按你核对的当前版本解除编辑锁；未重发上次操作" }); this.schedule();
  }

  composer(text: string): void {
    const artifact = this.state.selected; const port = sendPort(this.client);
    if (!artifact || !port || text.length > 8000) return;
    try { port.setDraft(this.key(artifact), text); this.patch({ composer: text }); }
    catch { this.patch({ error: "产物草稿未保存；未发送" }); }
  }

  async send(): Promise<void> {
    const artifact = this.state.selected; const port = sendPort(this.client); const text = this.state.composer;
    if (!artifact?.entryId || !port || !text.trim() || !this.current() || !this.state.loaded || this.sendLock()) return;
    const key = this.key(artifact); const epoch = this.epoch; const locks = sendLocks(this.client);
    if (locks.size >= 64) { this.patch({ error: "未确认发送已达上限；请先核对" }); return; }
    locks.set(key, { id: "", outcome: "pending", text, message: "正在发送产物消息…" }); mutationChanged(this.client);
    try {
      const result = await port.send({ botId: artifact.botId, artifactId: artifact.id, entryId: artifact.entryId, text });
      if (result.outcome === "unknown") locks.set(key, { id: result.id, outcome: "unknown", text, message: result.message });
      else {
        locks.delete(key);
        if (result.outcome === "succeeded" && port.draft(key) === text) port.setDraft(key, "");
      }
      if (this.current(epoch) && this.state.selected?.id === artifact.id) this.patch({ composer: port.draft(key), notice: result.message });
      port.recorded?.(result.id);
    } catch { locks.set(key, { id: "", outcome: "unknown", text, message: "发送结果未确认；保留草稿，禁止自动重发" }); }
    finally { mutationChanged(this.client); }
  }

  async reconcileSend(): Promise<void> {
    const artifact = this.state.selected; const port = sendPort(this.client); const lock = this.sendLock();
    if (!artifact || !port || !lock?.id || lock.outcome !== "unknown" || lock.reconciling || !this.current()) return;
    const key = this.key(artifact); const epoch = this.epoch;
    const locks = sendLocks(this.client);
    locks.set(key, { ...lock, reconciling: true }); mutationChanged(this.client);
    try {
      const result = await port.reconcile(lock.id);
      if (result.id !== lock.id) throw new Error("发送回执身份不匹配");
      if (result.outcome !== "unknown") {
        locks.delete(key);
        if (result.outcome === "succeeded" && port.draft(key) === lock.text) port.setDraft(key, "");
      }
      if (this.current(epoch) && this.state.selected?.id === artifact.id) this.patch({ composer: port.draft(key), notice: result.message });
      port.recorded?.(result.id);
    } catch { if (this.current(epoch)) this.patch({ error: "发送回执仍无法确认；未解锁或重发" }); }
    finally {
      const pending = locks.get(key);
      if (pending) locks.set(key, { ...pending, reconciling: false });
      mutationChanged(this.client);
    }
  }
}

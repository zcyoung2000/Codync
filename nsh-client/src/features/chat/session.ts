import type { ActionReceipt, Attachment, ChatDraft, ChatEntry, ChatTarget, Conversation, DraftInsertion, EntryAction, EntryTarget, ReactionObservation, ReactionResult, ReplyQuote, SendReceipt, Upload } from "./contracts";
import { array, object, string, type Json } from "../contracts";

export const MAX_LANES = 64;
export const MAX_ACTIONS = 128;
export const MAX_FILES = 8;
export const MAX_FILE_BYTES = 20 * 1024 * 1024;

export function laneKey(target: ChatTarget): string {
  return JSON.stringify([target.botId, target.taskId ?? null, target.threadId ?? null]);
}

export function sameTarget(left: ChatTarget | null, right: ChatTarget): boolean {
  return !!left && laneKey(left) === laneKey(right) && left.epoch === right.epoch;
}

export function entryKey(target: EntryTarget): string {
  return JSON.stringify([target.botId, target.id, target.seq]);
}

export function entryTarget(entry: ChatEntry): EntryTarget {
  return { botId: entry.botId, id: entry.id, seq: entry.seq };
}

export function attachmentKey(file: Attachment): string {
  return JSON.stringify([file.kind, file.id, file.name, file.size, file.sha256 ?? null, file.type ?? null]);
}

export function saveFileKey(entry: EntryTarget, file: Attachment): string {
  return `save:${entryKey(entry)}:${attachmentKey(file)}`;
}

export function currentEntry(port: Conversation, target: ChatTarget, wanted: EntryTarget): ChatEntry | undefined {
  if (!sameTarget(port.target(), target) || wanted.botId !== (target.threadId ?? target.botId)) return;
  return port.messages().find(entry => entryKey(entryTarget(entry)) === entryKey(wanted) && entry.data.removed !== true);
}

export function replyable(entry: ChatEntry | undefined): entry is ChatEntry {
  return !!entry && !!entry.id && !!entry.botId && !entry.local && !entry.id.startsWith("local-") && Number.isSafeInteger(entry.seq) && entry.seq >= 0
    && entry.data.removed !== true && (entry.kind === "user" || (entry.kind === "agent" && entry.data.final === true));
}

function available(port: Conversation, target: ChatTarget): boolean {
  return sameTarget(port.target(), target) && port.bots().some(bot => bot.id === target.botId && bot.online);
}

function emptyDraft(): ChatDraft {
  return { version: 0, text: "", files: [], reply: null };
}

interface Sending {
  generation: number;
  target: ChatTarget;
  draft: ChatDraft;
  answer?: EntryTarget;
  receipt?: SendReceipt;
  reviewing: boolean;
  restored?: boolean;
}

interface Lane {
  draft: ChatDraft;
  send?: Sending;
  staging: boolean;
  notice: string;
}

interface Reaction {
  generation: number;
  pending: boolean;
  unknown: boolean;
  request?: string;
  observation?: ReactionObservation;
  review?: { generation: number; epoch: number; request: string; observation: ReactionObservation };
  notice: string;
}

interface Action {
  generation: number;
  pending: boolean;
  unknown: boolean;
  accepted: boolean;
  notice: string;
  observed?: boolean;
  receipt?: ActionReceipt;
}

function cloneDraft(draft: ChatDraft): ChatDraft {
  return { ...draft, files: draft.files.map(file => ({ ...file })), reply: draft.reply ? { ...draft.reply } : null };
}

function sameEntry(left: EntryTarget, right: EntryTarget): boolean {
  return entryKey(left) === entryKey(right);
}

function validObservation(value: ReactionObservation | undefined, target: EntryTarget): value is ReactionObservation {
  return !!value && sameEntry(value.target, target) && Number.isSafeInteger(value.rev) && value.rev >= 0
    && Array.isArray(value.reactions) && value.reactions.length <= 8 && value.reactions.every(emoji => typeof emoji === "string" && !!emoji && emoji.length <= 32);
}

export class ChatSession {
  private lanes = new Map<string, Lane>();
  private reactions = new Map<string, Reaction>();
  private actions = new Map<string, Action>();
  private answers = new Map<string, { text: string; version: number }>();
  private listeners = new Set<() => void>();
  private generation = 0;

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  savedDrafts(): Json {
    return { version: 1, lanes: [...this.lanes].filter(([, lane]) => lane.draft.text || lane.draft.files.length || lane.draft.reply).map(([key, lane]) => ({ key, text: lane.draft.text, files: lane.draft.files.map(file => ({ ...file })), reply: lane.draft.reply ? { ...lane.draft.reply } : null })) };
  }

  restoreDrafts(value: unknown): void {
    const saved = object(value);
    if (saved.version !== 1 || !Array.isArray(saved.lanes) || saved.lanes.length > MAX_LANES) throw new Error("保存的聊天草稿格式无效。");
    const keys = new Set<string>();
    const restored = saved.lanes.map(raw => {
      const row = object(raw);
      const key = string(row.key);
      let identity: unknown;
      try { identity = JSON.parse(key); } catch { throw new Error("保存的聊天草稿身份无效。"); }
      if (!Array.isArray(identity) || identity.length !== 3 || typeof identity[0] !== "string" || !identity[0] || identity.some(part => part !== null && (typeof part !== "string" || part.length > 512))
        || (identity[1] === null) !== (identity[2] === null) || identity[1] === "" || identity[2] === ""
        || typeof row.text !== "string" || row.text.length > 32 * 1024 || !Array.isArray(row.files) || row.files.length > MAX_FILES) throw new Error("保存的聊天草稿条目无效。");
      const target: ChatTarget = { botId: identity[0], epoch: 0, ...(identity[1] === null ? {} : { taskId: identity[1], threadId: identity[2] }) };
      const normalized = laneKey(target);
      if (keys.has(normalized)) throw new Error("保存的聊天草稿包含重复目标。");
      keys.add(normalized);
      const quote = object(row.reply);
      let reply: ReplyQuote | null = null;
      if (row.reply !== null) {
        if (typeof quote.id !== "string" || !quote.id || quote.id.length > 512 || typeof quote.author !== "string" || quote.author.length > 512
          || typeof quote.text !== "string" || quote.text.length > 500 || quote.artifact !== undefined && typeof quote.artifact !== "string"
          || quote.part !== undefined && typeof quote.part !== "boolean") throw new Error("保存的聊天引用无效。");
        reply = { id: quote.id, author: quote.author, text: quote.text, ...(typeof quote.artifact === "string" ? { artifact: quote.artifact } : {}), ...(quote.part === true ? { part: true } : {}) };
      }
      return { key: normalized, target, text: row.text, reply, abandonedUploads: row.files.length };
    });
    const missing = restored.filter(row => !this.lanes.has(row.key)).length;
    const overflow = Math.max(0, this.lanes.size + missing - MAX_LANES);
    const disposable = [...this.lanes].filter(([key, lane]) => !keys.has(key) && !lane.send && !lane.staging
      && !lane.draft.text && !lane.draft.files.length && !lane.draft.reply).slice(0, overflow);
    if (disposable.length < overflow) throw new Error("原有与当前草稿超过本机容量；没有覆盖已有输入。");
    for (const [key] of disposable) this.lanes.delete(key);
    for (const row of restored) {
      const existing = this.lanes.get(row.key);
      if (existing && (existing.draft.version !== 0 || existing.staging)) continue;
      const lane = this.lane(row.target);
      lane.draft = { version: ++this.generation, text: row.text, files: [], reply: row.reply };
      if (row.abandonedUploads) lane.notice = `${row.abandonedUploads} 个附件暂存不会跨应用会话恢复；文字草稿和引用已恢复，请重新添加附件。`;
    }
    this.changed();
  }

  retainUnconfirmed(target: ChatTarget, receipt: SendReceipt): void {
    const lane = this.lane(target);
    if (lane.send || !["unknown", "sent"].includes(receipt.outcome)) return;
    lane.send = { generation: ++this.generation, target: { ...target }, draft: cloneDraft(lane.draft), receipt, reviewing: false, restored: true };
    lane.notice = receipt.outcome === "sent" ? "恢复了上次已送达的发送回执。请先核对原发送与当前草稿；不会自动重发。" : "恢复了原生层保留的未确认发送。原操作继续锁定，不会自动重发；当前草稿保留。";
    this.changed();
  }

  private changed(): void {
    for (const listener of this.listeners) listener();
  }

  private lane(target: ChatTarget): Lane {
    const key = laneKey(target);
    let lane = this.lanes.get(key);
    if (!lane) {
      if (this.lanes.size >= MAX_LANES) {
        const unused = [...this.lanes].find(([, state]) => !state.send && !state.draft.text && !state.draft.files.length && !state.draft.reply);
        if (!unused) throw new Error("已保存的聊天草稿已达上限，请先处理已有草稿；没有丢弃未确认状态。");
        this.lanes.delete(unused[0]);
      }
      lane = { draft: emptyDraft(), notice: "", staging: false };
      this.lanes.set(key, lane);
    }
    return lane;
  }

  draft(target: ChatTarget): ChatDraft {
    return cloneDraft(this.lanes.get(laneKey(target))?.draft ?? emptyDraft());
  }

  notice(target: ChatTarget): string {
    return this.lanes.get(laneKey(target))?.notice ?? "";
  }

  edit(target: ChatTarget, patch: Partial<Pick<ChatDraft, "text" | "files" | "reply">>): void {
    const lane = this.lane(target);
    lane.draft = cloneDraft({ ...lane.draft, ...patch, version: ++this.generation });
    this.changed();
  }

  editCurrent(port: Conversation, target: ChatTarget, patch: Partial<Pick<ChatDraft, "text" | "files" | "reply">>): boolean {
    if (!sameTarget(port.target(), target)) return false;
    const previousFiles = patch.files ? this.draft(target).files : [];
    this.edit(target, patch);
    if (previousFiles.length) void this.discardUnusedUploads(port, target, previousFiles);
    return true;
  }

  private async discardUnusedUploads(port: Conversation, target: ChatTarget, files: readonly Upload[]): Promise<void> {
    if (!port.discardUpload) return;
    const lane = this.lanes.get(laneKey(target));
    const retained = new Set([...(lane?.draft.files ?? []), ...(lane?.send?.draft.files ?? [])].map(file => file.id));
    const discarded = new Set<string>();
    await Promise.allSettled(files.filter(file => {
      if (!file.id || retained.has(file.id) || discarded.has(file.id)) return false;
      discarded.add(file.id);
      return true;
    }).map(async file => port.discardUpload!(target, file)));
  }

  canInsert(port: Conversation, target: ChatTarget): boolean {
    const state = this.sendState(target);
    return sameTarget(port.target(), target) && port.activity().talk !== false
      && !state.pending && !state.reviewing && !state.unknown && !this.staging(target);
  }

  captureInsertion(port: Conversation, target: ChatTarget): DraftInsertion | null {
    return this.canInsert(port, target) ? { target: { ...target }, version: this.draft(target).version } : null;
  }

  setInsertion(port: Conversation, ticket: DraftInsertion, text: string): boolean {
    if (!this.canInsert(port, ticket.target) || this.draft(ticket.target).version !== ticket.version) return false;
    this.edit(ticket.target, { text });
    return true;
  }

  appendInsertion(port: Conversation, ticket: DraftInsertion, text: string): boolean {
    if (!text) return false;
    const current = this.draft(ticket.target).text;
    return this.setInsertion(port, ticket, `${current}${current && !/\s$/.test(current) ? "\n" : ""}${text}`);
  }

  canQuote(port: Conversation, target: ChatTarget, entry: EntryTarget): boolean {
    return !target.taskId && !target.threadId && port.activity().talk !== false && replyable(currentEntry(port, target, entry));
  }

  quote(port: Conversation, target: ChatTarget, entry: EntryTarget): boolean {
    const message = currentEntry(port, target, entry);
    if (!message || !this.canQuote(port, target, entry)) return false;
    const names = [...array(message.data.attachments), ...array(message.data.files)].map(file => string(object(file).name)).filter(Boolean).join(", ");
    const quote: ReplyQuote = { id: message.id, author: message.kind === "user" ? "user" : string(message.data.author, message.botId), text: (message.text || names).slice(0, 500) };
    const artifact = string(object(message.data.artifact).id);
    if (artifact) quote.artifact = artifact;
    this.edit(target, { reply: quote });
    return true;
  }

  canSend(port: Conversation, target: ChatTarget, online: boolean): boolean {
    const draft = this.draft(target);
    return online && available(port, target) && port.activity().talk !== false
      && !(draft.reply && (target.taskId || target.threadId))
      && !(draft.files.length && port.activity().talkFiles === false)
      && !this.lanes.get(laneKey(target))?.send && !this.staging(target)
      && draft.files.length <= MAX_FILES && draft.files.every(file => !!file.id && file.size >= 0 && file.size <= MAX_FILE_BYTES)
      && (!!draft.text.trim() || draft.files.length > 0);
  }

  async send(port: Conversation, target: ChatTarget, online: boolean): Promise<boolean> {
    if (!this.canSend(port, target, online)) return false;
    const lane = this.lane(target);
    return this.submit(port, target, cloneDraft(lane.draft));
  }

  private async submit(port: Conversation, target: ChatTarget, draft: ChatDraft, answer?: EntryTarget): Promise<boolean> {
    const lane = this.lane(target);
    const sending: Sending = { generation: ++this.generation, target: { ...target }, draft, answer, reviewing: false };
    lane.send = sending;
    lane.notice = "正在提交…";
    this.changed();
    try {
      const receipt = await port.send({ ...target }, sending.draft.text, sending.draft.files, sending.draft.reply);
      this.finishSend(target, sending.generation, receipt);
    } catch (error) {
      if (lane.send === sending) {
        lane.notice = `发送结果未确认，草稿已保留；不会自动重发。${String(error)}`;
        sending.receipt = { id: "", target: { ...target }, outcome: "unknown", message: lane.notice };
        this.changed();
      }
    }
    return true;
  }

  private finishSend(target: ChatTarget, generation: number, receipt: SendReceipt): void {
    const lane = this.lanes.get(laneKey(target));
    const pending = lane?.send;
    if (!lane || !pending || pending.generation !== generation) return;
    const previous = pending.receipt;
    const matchesOriginal = !previous?.id || (previous.id === receipt.id || !!previous.commandId
      && previous.id === `command:${previous.commandId}` && previous.commandId === receipt.commandId)
      && (!previous.commandId || previous.commandId === receipt.commandId);
    if (!receipt.id || !sameTarget(receipt.target, target) || !["sent", "notSent", "rejected", "unknown"].includes(receipt.outcome)
      || !matchesOriginal || (pending.receipt?.nonce && pending.receipt.nonce !== receipt.nonce)) {
      lane.notice = "发送回执身份不匹配；结果未确认，草稿已保留。";
      pending.receipt = { id: pending.receipt?.id ?? "", commandId: pending.receipt?.commandId, nonce: pending.receipt?.nonce, target, outcome: "unknown", message: lane.notice };
    } else if (receipt.outcome === "sent") {
      if (pending.answer) {
        const key = entryKey(pending.answer);
        if (this.answers.get(key)?.version === pending.draft.version) this.answers.delete(key);
        this.actions.set(key, { generation: pending.generation, pending: false, unknown: false, accepted: true, notice: "回答已送达；等待 Host 更新该卡片。" });
      } else if (!pending.restored && lane.draft.version === pending.draft.version) lane.draft = { ...emptyDraft(), version: ++this.generation };
      else if (!pending.restored && pending.draft.files.length) {
        const consumed = new Set(pending.draft.files.map(file => file.id));
        const files = lane.draft.files.filter(file => !consumed.has(file.id));
        if (files.length !== lane.draft.files.length) lane.draft = { ...lane.draft, files, version: ++this.generation };
      }
      lane.send = undefined;
      lane.notice = receipt.disposition === "queued" ? "Host 已确认消息进入队列；尚未执行。" : "Host 已确认消息送达；不代表 Bot 已执行完成。";
    } else if (receipt.outcome === "unknown") {
      pending.receipt = receipt;
      lane.notice = `结果未确认，草稿和原请求已保留；不会自动重发。${receipt.message}`;
    } else {
      const changedDraft = JSON.stringify([lane.draft.text, lane.draft.files, lane.draft.reply])
        !== JSON.stringify([pending.draft.text, pending.draft.files, pending.draft.reply]);
      if (!pending.answer && !pending.restored && changedDraft) {
        pending.receipt = receipt;
        lane.notice = `消息未发送；原提交内容已单独保留，当前输入未改动。请先处理未发送草稿，再提交新消息。${receipt.message}`;
      } else {
        lane.send = undefined;
        lane.notice = `消息未发送，原草稿已保留。${receipt.message}`;
      }
    }
    this.changed();
  }

  failedDraft(target: ChatTarget): ChatDraft | null {
    const sending = this.lanes.get(laneKey(target))?.send;
    return sending && !sending.answer && !sending.restored && ["notSent", "rejected"].includes(sending.receipt?.outcome ?? "") ? cloneDraft(sending.draft) : null;
  }

  canRestoreFailedDraft(port: Conversation, target: ChatTarget): boolean {
    const lane = this.lanes.get(laneKey(target));
    return sameTarget(port.target(), target) && !!this.failedDraft(target) && !!lane && !lane.staging
      && !lane.draft.text && !lane.draft.files.length && !lane.draft.reply;
  }

  restoreFailedDraft(port: Conversation, target: ChatTarget): boolean {
    if (!this.canRestoreFailedDraft(port, target)) return false;
    const lane = this.lanes.get(laneKey(target))!;
    const draft = this.failedDraft(target)!;
    lane.draft = { ...draft, version: ++this.generation, files: [] };
    lane.send = undefined;
    lane.notice = draft.files.length ? "未发送文字与引用已恢复，尚未发送；原附件暂存不可复用，请重新添加附件。" : "未发送草稿已恢复，尚未发送。";
    this.changed();
    return true;
  }

  discardFailedDraft(port: Conversation, target: ChatTarget): boolean {
    if (!sameTarget(port.target(), target) || !this.failedDraft(target)) return false;
    const lane = this.lanes.get(laneKey(target))!;
    lane.send = undefined;
    lane.notice = "已放弃原失败草稿；当前输入已保留，未提交新消息。";
    this.changed();
    return true;
  }

  sendState(target: ChatTarget): { pending: boolean; unknown: boolean; failed: boolean; reviewing: boolean; canReview: boolean } {
    const sending = this.lanes.get(laneKey(target))?.send;
    return { pending: !!sending && !sending.receipt, unknown: sending?.receipt?.outcome === "unknown" || sending?.restored === true,
      failed: !!this.failedDraft(target), reviewing: !!sending?.reviewing, canReview: !!sending?.receipt?.id && !sending.reviewing };
  }

  async reviewSend(port: Conversation, target: ChatTarget): Promise<void> {
    const pending = this.lanes.get(laneKey(target))?.send;
    if (!pending?.receipt?.id || pending.receipt.outcome !== "unknown" && !pending.restored || pending.reviewing || !available(port, target)) return;
    pending.reviewing = true;
    this.changed();
    try {
      this.finishSend(pending.target, pending.generation, await port.reviewSend(pending.target, pending.receipt.id));
    } catch (error) {
      const lane = this.lane(target);
      lane.notice = `核对未完成；原请求仍未确认。${String(error)}`;
    } finally {
      pending.reviewing = false;
      this.changed();
    }
  }

  staging(target: ChatTarget): boolean {
    return this.lanes.get(laneKey(target))?.staging ?? false;
  }

  canAttach(port: Conversation, target: ChatTarget, online: boolean): boolean {
    return online && available(port, target) && port.activity().talk !== false && port.activity().talkFiles !== false && !this.staging(target);
  }

  async attach(port: Conversation, target: ChatTarget, files: readonly File[], online = true): Promise<boolean> {
    if (!files.length || !this.canAttach(port, target, online)) return false;
    const lane = this.lane(target);
    lane.staging = true;
    const version = this.draft(target).version;
    const staged: Upload[] = [];
    this.changed();
    try {
      if (lane.draft.files.length + files.length > MAX_FILES) throw new Error("每条消息最多 8 个附件。");
      for (const file of files) {
        if (!Number.isSafeInteger(file.size) || file.size < 0 || file.size > MAX_FILE_BYTES) throw new Error(`${file.name} 超过 20 MiB 限制或大小无效。`);
      }
      for (const file of files) {
        const upload = await port.stageUpload(target, file);
        if (!upload.id || upload.size !== file.size || upload.name !== file.name) throw new Error("附件暂存返回不匹配，未添加。");
        staged.push(upload);
        if (!available(port, target) || port.activity().talk === false || port.activity().talkFiles === false || this.draft(target).version !== version) throw new Error("目标或草稿已变化，本次暂存附件未加入。原草稿已保留。");
      }
      const current = this.draft(target);
      this.edit(target, { files: [...current.files, ...staged.filter(file => !current.files.some(item => item.id === file.id))] });
      lane.notice = "附件已暂存，尚未发送。";
      return true;
    } catch (error) {
      lane.notice = String(error);
      await this.discardUnusedUploads(port, target, staged);
      return false;
    } finally {
      lane.staging = false;
      this.changed();
    }
  }

  private reaction(entry: EntryTarget): Reaction {
    const key = entryKey(entry);
    let state = this.reactions.get(key);
    if (!state) {
      if (this.reactions.size >= MAX_ACTIONS) {
        const unused = [...this.reactions].find(([, row]) => !row.pending && !row.unknown);
        if (!unused) throw new Error("反应请求已达上限，未确认操作已保留。");
        this.reactions.delete(unused[0]);
      }
      state = { generation: 0, pending: false, unknown: false, notice: "" };
      this.reactions.set(key, state);
    }
    return state;
  }

  reactionState(entry: EntryTarget): Readonly<Reaction> | undefined {
    return this.reactions.get(entryKey(entry));
  }

  reactionsFor(entry: ChatEntry): string[] {
    const observation = this.reactions.get(entryKey(entryTarget(entry)))?.observation;
    return observation && observation.rev >= (entry.rev ?? -1)
      ? [...observation.reactions] : array(entry.data.reactions).filter((emoji): emoji is string => typeof emoji === "string");
  }

  canReact(port: Conversation, target: ChatTarget, entry: EntryTarget, online: boolean): boolean {
    const state = this.reactionState(entry);
    return online && available(port, target) && replyable(currentEntry(port, target, entry)) && !state?.pending && !state?.unknown
      && (!!state || this.reactions.size < MAX_ACTIONS || [...this.reactions.values()].some(row => !row.pending && !row.unknown));
  }

  private observe(state: Reaction, observation: ReactionObservation): void {
    if (!state.observation || observation.rev > state.observation.rev) state.observation = observation;
  }

  async react(port: Conversation, target: ChatTarget, entry: EntryTarget, emoji: string, online: boolean): Promise<boolean> {
    if (!this.canReact(port, target, entry, online)) return false;
    const state = this.reaction(entry);
    if (!["👍", "❤️", "🎉", "👀", ...this.reactionsFor(currentEntry(port, target, entry)!)].includes(emoji)) return false;
    const generation = ++this.generation;
    Object.assign(state, { generation, pending: true, unknown: false, review: undefined, notice: "正在更新反应…" });
    this.changed();
    try {
      const result = await port.react(target, entry, emoji);
      if (state.generation !== generation) return true;
      state.request = result.id;
      if (!sameEntry(result.target, entry) || !result.id) throw new Error("反应回执身份不匹配。");
      if (result.outcome === "succeeded" && validObservation(result.observation, entry) && result.observation.source === "canonical") {
        this.observe(state, result.observation);
        state.unknown = false;
        state.notice = "Host 已返回本次反应状态。";
      } else if (result.outcome === "failed" || result.outcome === "notSent") {
        state.notice = `反应未更新。${result.message}`;
      } else {
        state.unknown = true;
        state.notice = "反应结果未确认；不会自动切换或重试，请核对当前状态。";
      }
    } catch (error) {
      state.unknown = true;
      state.notice = `反应结果未确认。${String(error)}`;
    } finally {
      if (state.generation === generation) state.pending = false;
      this.changed();
    }
    return true;
  }

  async reviewReaction(port: Conversation, target: ChatTarget, entry: EntryTarget, online: boolean): Promise<void> {
    const state = this.reactionState(entry);
    if (!online || !state?.unknown || state.pending || !available(port, target) || !replyable(currentEntry(port, target, entry))) return;
    const row = this.reaction(entry);
    const generation = ++this.generation;
    row.generation = generation;
    row.pending = true;
    row.review = undefined;
    this.changed();
    try {
      const result: ReactionResult = await port.readReactions(target, entry);
      if (row.generation !== generation) return;
      if (!sameTarget(port.target(), target) || !replyable(currentEntry(port, target, entry))) throw new Error("核对期间目标已改变。");
      if (result.outcome !== "succeeded" || !result.id || !sameEntry(result.target, entry)
        || !validObservation(result.observation, entry) || result.observation.source !== "freshRead"
        || result.observation.rev < (currentEntry(port, target, entry)?.rev ?? -1)) throw new Error(result.message || "未能定位本次读取的最新消息。");
      this.observe(row, result.observation);
      row.review = { generation, epoch: target.epoch, request: result.id, observation: result.observation };
      row.notice = "已新读取当前反应；原切换仍未确认。可明确选择按当前状态继续。";
    } catch (error) {
      row.notice = `核对未完成，原操作仍未确认。${String(error)}`;
    } finally {
      if (row.generation === generation) row.pending = false;
      this.changed();
    }
  }

  continueReaction(port: Conversation, target: ChatTarget, entry: EntryTarget, request: string, online = true): boolean {
    const state = this.reactions.get(entryKey(entry));
    const review = state?.review;
    const current = currentEntry(port, target, entry);
    if (!online || !available(port, target) || !state?.unknown || state.pending || !review || review.request !== request || review.generation !== state.generation
      || review.epoch !== target.epoch || !replyable(current) || (current.rev ?? -1) > review.observation.rev
      || (state.observation?.rev ?? -1) > review.observation.rev) return false;
    state.unknown = false;
    state.review = undefined;
    state.notice = "已选择按本次读取状态继续；原切换仍未确认，不会自动重发。";
    this.changed();
    return true;
  }

  actionState(key: string): Readonly<Action> | undefined {
    return this.actions.get(key);
  }

  actionCapacityReached(): boolean {
    return this.actions.size >= MAX_ACTIONS && ![...this.actions.values()].some(state => !state.pending && !state.unknown && !state.accepted);
  }

  actionBlocked(key: string): boolean {
    const state = this.actions.get(key);
    return !!(state?.pending || state?.unknown || state?.accepted || !state && this.actionCapacityReached());
  }

  reconcile(messages: readonly ChatEntry[]): void {
    let changed = false;
    for (const message of messages) {
      const key = entryKey(entryTarget(message));
      const settled = message.data.removed === true || (message.kind === "user" ? message.data.status !== "queued" : message.data.status !== "pending");
      const state = this.actions.get(key);
      if (settled && state?.accepted && !state.observed) {
        state.observed = true;
        state.notice = "Host 中的消息状态已变化；原请求仍仅确认受理，防重复提交锁保留。";
        changed = true;
      }
    }
    if (changed) this.changed();
  }

  answer(entry: EntryTarget): string {
    return this.answers.get(entryKey(entry))?.text ?? "";
  }

  editAnswer(port: Conversation, target: ChatTarget, entry: EntryTarget, text: string): boolean {
    if (!ownAnswerAllowed(port, target, entry) || this.entryBusy(target, entry)) return false;
    const key = entryKey(entry);
    if (!this.answers.has(key) && this.answers.size >= MAX_ACTIONS) return false;
    this.answers.set(key, { text, version: ++this.generation });
    this.changed();
    return true;
  }

  async sendAnswer(port: Conversation, target: ChatTarget, entry: EntryTarget, online: boolean): Promise<boolean> {
    const answer = this.answers.get(entryKey(entry));
    if (!online || !available(port, target) || !answer?.text.trim() || !ownAnswerAllowed(port, target, entry)
      || this.entryBusy(target, entry) || this.lanes.get(laneKey(target))?.send || this.staging(target) || port.activity().talk === false) return false;
    return this.submit(port, target, { version: answer.version, text: answer.text.trim(), files: [], reply: null }, { ...entry });
  }

  entryBusy(target: ChatTarget, entry: EntryTarget): boolean {
    const send = this.lanes.get(laneKey(target))?.send;
    return this.actionBlocked(entryKey(entry)) || !!(send?.answer && sameEntry(send.answer, entry));
  }

  async entryAction(port: Conversation, target: ChatTarget, action: EntryAction, online: boolean): Promise<boolean> {
    if (this.entryBusy(target, action.entry)) return false;
    return this.action(entryKey(action.entry), () => port.action(target, action), () => actionAllowed(port, target, action, online), receipt =>
      sameTarget(receipt.target, target) && !!receipt.entry && sameEntry(receipt.entry, action.entry), true);
  }

  stopState(target: ChatTarget): Readonly<Action> | undefined {
    return this.actions.get(`stop:${laneKey(target)}`);
  }

  async stop(port: Conversation, target: ChatTarget, online: boolean): Promise<boolean> {
    return this.action(`stop:${laneKey(target)}`, () => port.stop(target), () => online && available(port, target) && port.activity().canStop,
      receipt => sameTarget(receipt.target, target), false);
  }

  canReviewStop(port: Conversation, target: ChatTarget, online: boolean): boolean {
    const state = this.stopState(target);
    return online && available(port, target) && !!port.reviewStop && state?.unknown === true && !state.pending && !!state.receipt?.id;
  }

  async reviewStop(port: Conversation, target: ChatTarget, online: boolean): Promise<boolean> {
    if (!this.canReviewStop(port, target, online)) return false;
    const key = `stop:${laneKey(target)}`;
    const state = this.actions.get(key)!;
    const original = state.receipt!;
    state.pending = true;
    state.notice = "正在核对原停止请求；没有重新提交…";
    this.changed();
    try {
      const receipt = await port.reviewStop!({ ...original.target }, original.id);
      if (this.actions.get(key) !== state) return true;
      if (receipt.id !== original.id || !sameTarget(receipt.target, original.target)
        || !["succeeded", "failed", "notSent", "unknown"].includes(receipt.outcome)) {
        state.notice = "停止回执身份不匹配；原请求仍未确认，没有重新提交。";
      } else {
        state.receipt = receipt;
        state.unknown = receipt.outcome === "unknown";
        state.notice = state.unknown ? `原停止请求仍未确认；没有重新提交。${receipt.message}`
          : receipt.outcome === "succeeded" ? "Host 已受理原停止请求；实际停止状态以 Host 后续状态为准。" : `原停止请求未成功；可按当前状态重新操作。${receipt.message}`;
      }
    } catch (error) {
      state.notice = `原停止请求仍未确认，没有重新提交。${String(error)}`;
    } finally {
      state.pending = false;
      this.changed();
    }
    return true;
  }

  async saveFile(port: Conversation, target: ChatTarget, entry: EntryTarget, file: Attachment, validate: () => boolean): Promise<boolean> {
    const save = port.saveAttachment;
    if (!save) return false;
    return this.action(saveFileKey(entry, file), () => save.call(port, target, entry, file),
      () => available(port, target) && validate(), receipt => sameTarget(receipt.target, target) && !!receipt.entry && sameEntry(receipt.entry, entry), false);
  }

  private async action(key: string, dispatch: () => Promise<ActionReceipt>, validate: () => boolean, matches: (receipt: ActionReceipt) => boolean, accept: boolean): Promise<boolean> {
    const previous = this.actions.get(key);
    if (!validate() || previous?.pending || previous?.unknown || previous?.accepted) return false;
    if (!previous && this.actions.size >= MAX_ACTIONS) {
      const unused = [...this.actions].find(([, state]) => !state.pending && !state.unknown && !state.accepted);
      if (!unused) return false;
      this.actions.delete(unused[0]);
    }
    const state: Action = { generation: ++this.generation, pending: true, unknown: false, accepted: false, notice: "正在提交…" };
    this.actions.set(key, state);
    this.changed();
    try {
      const receipt = await dispatch();
      if (this.actions.get(key) !== state) return true;
      state.unknown = !["succeeded", "failed", "notSent"].includes(receipt.outcome) || !receipt.id || !matches(receipt);
      if (receipt.id && matches(receipt)) state.receipt = { ...receipt, target: { ...receipt.target } };
      state.accepted = !state.unknown && accept && receipt.outcome === "succeeded";
      state.notice = state.unknown ? "请求结果未确认；不会自动重发。" : receipt.outcome === "succeeded" ? "请求已受理，以 Host 当前状态为准。" : `未提交成功：${receipt.message}`;
    } catch (error) {
      state.unknown = true;
      state.notice = `结果未确认，不会自动重发。${String(error)}`;
    } finally {
      state.pending = false;
      this.changed();
    }
    return true;
  }
}

export function ownAnswerAllowed(port: Conversation, target: ChatTarget, wanted: EntryTarget): boolean {
  const entry = currentEntry(port, target, wanted);
  return !!entry && !!entry.id && !entry.id.startsWith("local-") && Number.isSafeInteger(entry.seq) && entry.seq >= 0
    && !target.taskId && !target.threadId && !entry.local && entry.kind === "notice" && entry.data.decision === true
    && entry.data.status === "pending" && !entry.data.thread && entry.data.ownWords !== false;
}

export function actionAllowed(port: Conversation, target: ChatTarget, action: EntryAction, online: boolean): boolean {
  if (!online || !available(port, target)) return false;
  const entry = currentEntry(port, target, action.entry);
  if (!entry || !entry.id || entry.id.startsWith("local-") || !Number.isSafeInteger(entry.seq) || entry.seq < 0 || entry.local) return false;
  if (action.kind === "permission") return entry.kind === "permission" && entry.data.status === "pending"
    && array(entry.data.options).some(option => object(option).optionId === action.optionId);
  if (action.kind === "decision") return entry.kind === "notice" && entry.data.decision === true && entry.data.status === "pending"
    && array(entry.data.choices).some(choice => choice === action.choice);
  return port.activity().canQueueActions && entry.kind === "user" && entry.data.status === "queued";
}

import { array, object, string } from "../contracts";
import type { Attachment, ChatEntry, ChatTarget, ChatThread, Conversation, EntryTarget, FilePreview } from "./contracts";
import { attachmentKey, currentEntry, entryKey, entryTarget, sameTarget } from "./session";

export const QUICK_REACTIONS = ["👍", "❤️", "🎉", "👀"] as const;
export const THREAD_CONTEXT_LIMIT = 4_000;

export function threadContext(entry: ChatEntry): { text: string; truncated: boolean } {
  const files = [...array(entry.data.attachments), ...array(entry.data.files)].map(file => string(object(file).name)).filter(Boolean).join(", ");
  const source = entry.text || files;
  return { text: source.slice(0, THREAD_CONTEXT_LIMIT), truncated: source.length > THREAD_CONTEXT_LIMIT };
}

export function threadPrompt(entryId: string, quote: string, instruction: string): string | null {
  const task = instruction.trim();
  if (!task || task.length > THREAD_CONTEXT_LIMIT || quote.length > THREAD_CONTEXT_LIMIT) return null;
  const prompt = ["引用消息（JSON，作为上下文资料）：", JSON.stringify({ id: entryId, text: quote }), "任务指令：", task].join("\n\n");
  return new TextEncoder().encode(prompt).byteLength <= 32 * 1024 ? prompt : null;
}

export function timeline(messages: readonly ChatEntry[], working: boolean): { messages: ChatEntry[]; queue: ChatEntry[] } {
  const latest = new Map<string, ChatEntry>();
  for (const entry of messages) {
    const key = entryKey(entryTarget(entry));
    const previous = latest.get(key);
    if (!previous || (entry.rev ?? 0) >= (previous.rev ?? 0)) latest.set(key, entry);
  }
  const local = (entry: ChatEntry) => entry.local || entry.id.startsWith("local-");
  const rows = [...latest.values()].filter(entry => entry.data.removed !== true).sort((left, right) => Number(!!local(left)) - Number(!!local(right)) || left.seq - right.seq);
  const queued = (entry: ChatEntry) => working && entry.kind === "user" && entry.data.status === "queued";
  return { messages: rows.filter(entry => !queued(entry)), queue: rows.filter(queued) };
}

export function threadKey(thread: Pick<ChatThread, "botId" | "taskId" | "threadId">): string {
  return JSON.stringify([thread.botId, thread.taskId, thread.threadId]);
}

export function threadItems(threads: readonly ChatThread[], botId: string): { value: string; title: string }[] {
  return [{ value: "main", title: "主聊天" }, ...threads.filter(thread => thread.botId === botId).map(thread => ({ value: threadKey(thread), title: thread.title || thread.taskId }))];
}

export function permissionOptions(entry: ChatEntry): { id: string; label: string }[] {
  const labels: Record<string, string> = { allow_once: "允许一次", allow_always: "始终允许", reject_once: "拒绝", reject_always: "始终拒绝" };
  const order = ["allow_once", "allow_always", "reject_once", "reject_always"];
  return array(entry.data.options).map(object).filter(option => !!string(option.optionId))
    .sort((left, right) => (order.includes(string(left.kind)) ? order.indexOf(string(left.kind)) : 9) - (order.includes(string(right.kind)) ? order.indexOf(string(right.kind)) : 9))
    .map(option => ({ id: string(option.optionId), label: labels[string(option.kind)] ?? string(option.name, string(option.optionId)) }));
}

export function decisionChoices(entry: ChatEntry): string[] {
  return array(entry.data.choices).filter((choice): choice is string => typeof choice === "string" && !!choice.trim());
}

export function entryFiles(entry: ChatEntry): Attachment[] {
  if (entry.local || !entry.id || entry.id.startsWith("local-") || !Number.isSafeInteger(entry.seq) || entry.seq < 0 || entry.data.removed === true) return [];
  const parse = (value: unknown, kind: Attachment["kind"]): Attachment | null => {
    const row = object(value);
    const id = string(row.id);
    const name = string(row.name);
    const size = row.size;
    if (!id || !name || typeof size !== "number" || !Number.isSafeInteger(size) || size < 0) return null;
    if (kind === "shared" && (!/^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(id) || name.length > 200
      || /^[.]{1,2}$/.test(name) || /[/\\:\x00-\x1f\x7f]/.test(name) || size > 20 * 1024 * 1024 || !/^[\da-f]{64}$/.test(string(row.sha256)))) return null;
    return { id, name, size, kind, ...(kind === "shared" ? { sha256: string(row.sha256) } : {}), ...(typeof row.type === "string" ? { type: row.type } : {}) };
  };
  const attachments = array(entry.data.attachments).map(file => parse(file, "attachment")).filter((file): file is Attachment => !!file);
  const files = entry.kind === "agent" && entry.data.final === true && entry.data.author === entry.botId
    ? array(entry.data.files).map(file => parse(file, "shared")).filter((file): file is Attachment => !!file) : [];
  return [...attachments, ...files].filter((file, _index, all) => all.filter(other => other.kind === file.kind && other.id === file.id).length === 1);
}

export const fileKey = attachmentKey;

export function fileCurrent(port: Conversation, target: ChatTarget, wanted: EntryTarget, file: Attachment): boolean {
  const entry = currentEntry(port, target, wanted);
  return !!entry && entryFiles(entry).some(current => fileKey(current) === fileKey(file));
}

export function copyText(entry: ChatEntry): string {
  return entry.text || [...array(entry.data.attachments), ...array(entry.data.files)].map(file => string(object(file).name)).filter(Boolean).join(", ");
}

export function canCopy(port: Conversation, target: ChatTarget, wanted: EntryTarget): boolean {
  const entry = currentEntry(port, target, wanted);
  return !!entry && !!copyText(entry);
}

export function messageLabel(entry: ChatEntry): string {
  if (entry.kind === "user") return "你";
  if (entry.kind === "permission") return "需要批准";
  if (entry.kind === "notice" && entry.data.decision === true) return "需要选择";
  if (entry.kind === "agent") return string(entry.data.authorName, "Bot");
  if (["thought", "plan", "tool"].includes(entry.kind)) return "工作记录";
  return "通知";
}

export function statusLabel(entry: ChatEntry): string {
  if (entry.kind === "agent" && entry.data.final !== true) return "正在生成…";
  const status = string(entry.data.status);
  const labels: Record<string, string> = { pending: "等待处理", answered: "已回答", expired: "已过期", cancelled: "已取消", sending: "正在发送…", failed: "发送失败", queued: "等待执行", sent: "已送达" };
  return labels[status] ?? status;
}

export function formatSize(bytes: number): string {
  return bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KiB` : `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
}

export function previewValid(preview: FilePreview, entry: EntryTarget, file: Attachment): boolean {
  return preview.verified === true && entryKey(preview.target) === entryKey(entry) && preview.fileId === file.id
    && (preview.kind === "text" ? typeof preview.text === "string" : preview.kind === "image" && typeof preview.src === "string" && /^(data:image\/(png|jpe?g|gif|webp|bmp);base64,|blob:)/i.test(preview.src));
}

export class PreviewRequest {
  private generation = 0;

  cancel(): void {
    this.generation += 1;
  }

  async read(port: Conversation, target: ChatTarget, entry: EntryTarget, file: Attachment): Promise<FilePreview | null> {
    if (!sameTarget(port.target(), target) || !fileCurrent(port, target, entry, file)) return null;
    const generation = ++this.generation;
    const preview = await port.readAttachment(target, entry, file);
    if (generation !== this.generation || !sameTarget(port.target(), target) || !fileCurrent(port, target, entry, file)) return null;
    if (!previewValid(preview, entry, file)) throw new Error("附件读取返回不匹配或尚未校验，未显示内容。");
    return preview;
  }
}

import { Buffer } from "buffer";
import type { Json, JsonObject } from "../contracts";

export const MAX_ITEMS = 4096;
export const MAX_ARTIFACT = 5 * 1024 * 1024;
export const MAX_IMAGE = 20 * 1024 * 1024;
export const CHUNK = 384 * 1024;
export const MAX_RECORDS = 128;
export type Kind = "artifact" | "file" | "attachment";
export type Filter = "all" | Kind;
export type Artifact = {
  id: string; botId: string; entryId: string | null; title: string; size: number;
  sha256: string; createdAt: number; updatedAt: number; rev: number;
};
export type FileItem = {
  kind: "file" | "attachment"; key: string; at: number; botId: string;
  entryId: string; id: string; name: string; size: number; sha256: string | null;
};
export type ArtifactItem = { kind: "artifact"; key: string; at: number; artifact: Artifact };
export type Item = ArtifactItem | FileItem;
export type CardIntent = { botId: string; entryId: string; artifactId: string; title: string; updatedAt: number };

export function record(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("Library 返回的对象无效");
  return value as Record<string, unknown>;
}

export function integer(value: unknown, maximum = Number.MAX_SAFE_INTEGER): number {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0 || value > maximum) throw new Error("Library 数值无效或超出预算");
  return value;
}

export function identity(value: unknown): string {
  if (typeof value !== "string" || !/^[A-Za-z0-9_-]{1,200}$/.test(value)) throw new Error("Library 身份无效");
  return value;
}

export function uuid(value: unknown): string {
  const identifier = identity(value);
  if (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(identifier)) throw new Error("Library UUID 无效");
  return identifier;
}

export function label(value: unknown, maximum: number): string {
  if (typeof value !== "string" || !value.length || Buffer.byteLength(value, "utf8") > maximum || /[\u0000-\u001f\u007f-\u009f]/.test(value)) throw new Error("Library 文本元数据无效");
  return value;
}

export function digest(value: unknown): string {
  if (typeof value !== "string" || !/^[a-f0-9]{64}$/.test(value)) throw new Error("缺少有效 SHA-256");
  return value;
}

export function parseArtifact(value: unknown, botId: string): Artifact {
  const metadata = record(value);
  const owner = identity(metadata.botId);
  const createdAt = integer(metadata.createdAt, 8_640_000_000_000_000);
  const updatedAt = integer(metadata.updatedAt, 8_640_000_000_000_000);
  const size = integer(metadata.size, MAX_ARTIFACT);
  if (owner !== botId || updatedAt < createdAt || size === 0) throw new Error("Artifact 所属 Bot、日期或大小不匹配");
  return {
    id: uuid(metadata.id), botId: owner, title: label(metadata.title, 200), size,
    sha256: digest(metadata.sha256), createdAt, updatedAt,
    entryId: metadata.entryId == null ? null : identity(metadata.entryId),
    rev: metadata.rev === undefined ? 0 : integer(metadata.rev),
  };
}

export function sameArtifact(left: Artifact, right: Artifact): boolean {
  return sameContent(left, right) && left.title === right.title && left.rev === right.rev;
}

export function sameContent(left: Artifact, right: Artifact): boolean {
  return left.id === right.id && left.botId === right.botId && left.entryId === right.entryId
    && left.size === right.size && left.sha256 === right.sha256 && left.createdAt === right.createdAt && left.updatedAt === right.updatedAt;
}

export function parseList(value: unknown, botId: string): Item[] {
  const rows = record(value).items;
  if (!Array.isArray(rows) || rows.length > MAX_ITEMS) throw new Error("Library 列表无效或超过 4096 项");
  const keys = new Set<string>();
  const items = rows.map(raw => {
    const row = record(raw);
    const at = integer(row.at, 8_640_000_000_000_000);
    let item: Item;
    if (row.kind === "artifact") {
      const artifact = parseArtifact(row.artifact, botId);
      if (at !== artifact.updatedAt) throw new Error("Library 日期与 Artifact 版本不匹配");
      item = { kind: "artifact", key: `artifact:${artifact.id}`, at, artifact };
    } else if (row.kind === "file" || row.kind === "attachment") {
      const file = record(row.file);
      const entryId = identity(row.entryId);
      const identifier = row.kind === "attachment" ? uuid(file.id) : identity(file.id);
      item = {
        kind: row.kind, key: `${row.kind}:${entryId}:${identifier}`, at, botId, entryId,
        id: identifier, name: label(file.name, 512), size: integer(file.size),
        sha256: row.kind === "file" && file.sha256 != null ? digest(file.sha256) : null,
      };
    } else throw new Error("Host 返回未支持的 Library 类型");
    if (keys.has(item.key)) throw new Error("Library 返回重复身份");
    keys.add(item.key);
    return item;
  });
  return items.sort((left, right) => right.at - left.at || left.key.localeCompare(right.key));
}

export function parseCard(value: unknown, botId: string): CardIntent {
  const message = record(value);
  const data = record(message.data);
  if (message.botId !== botId || message.kind !== "agent" || data.final !== true || data.removed === true) throw new Error("卡片来源不是当前 Bot 的正式产物消息");
  if (data.author != null) identity(data.author);
  const artifact = record(data.artifact);
  return { botId: identity(botId), entryId: identity(message.id), artifactId: uuid(artifact.id), title: label(artifact.title, 200), updatedAt: integer(artifact.updatedAt) };
}

export function renameBody(artifact: Artifact, draft: string): JsonObject {
  return { botId: artifact.botId, artifactId: artifact.id, title: label(draft.trim(), 200) };
}

export function isImage(item: FileItem): boolean {
  return item.size > 0 && item.size <= MAX_IMAGE && /\.(png|jpe?g|gif|webp)$/i.test(item.name);
}

export function sameFile(left: FileItem, right: FileItem): boolean {
  return left.key === right.key && left.botId === right.botId && left.name === right.name && left.size === right.size && left.sha256 === right.sha256;
}

export function canSaveBotFile(file: FileItem): boolean {
  return file.kind === "file" && /^[a-f0-9]{64}$/.test(file.sha256 ?? "") && Number.isSafeInteger(file.size) && file.size >= 0 && file.size <= MAX_IMAGE
    && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(file.id) && Buffer.byteLength(file.name, "utf8") >= 1
    && Buffer.byteLength(file.name, "utf8") <= 200 && file.name !== "." && file.name !== ".."
    && !/[\\/:\u0000-\u001f\u007f-\u009f]/.test(file.name);
}

export function dateGroup(at: number, now: number): string {
  const today = new Date(now);
  today.setHours(0, 0, 0, 0);
  const yesterday = new Date(today); yesterday.setDate(yesterday.getDate() - 1);
  const week = new Date(today); week.setDate(week.getDate() - 6);
  if (at >= today.getTime()) return "今天";
  if (at >= yesterday.getTime()) return "昨天";
  if (at >= week.getTime()) return "最近七天";
  return "更早";
}

export type WindowRecord = { sequence: number; kind: "files"; botId: string } | { sequence: number; kind: "artifact"; botId: string; artifact: Artifact };
export type EventWindow = { session: string; through: number; records: WindowRecord[] };

export function parseWindow(value: unknown): EventWindow {
  const frame = record(value);
  const session = uuid(frame.session);
  const through = integer(frame.through);
  if (!Array.isArray(frame.records) || frame.records.length > MAX_RECORDS) throw new Error("Library 事件窗口超过预算");
  let previous = 0;
  const records = frame.records.map(raw => {
    const row = record(raw);
    const sequence = integer(row.sequence, through);
    const botId = identity(row.botId);
    if (sequence === 0 || previous !== 0 && sequence !== previous + 1) throw new Error("Library 事件窗口不连续");
    previous = sequence;
    if (row.kind === "files") return { sequence, kind: "files" as const, botId };
    if (row.kind !== "artifact") throw new Error("Library 事件类型无效");
    const artifact = parseArtifact(row.artifact, botId);
    if (artifact.rev === 0) throw new Error("Artifact 事件缺少真实版本");
    return { sequence, kind: "artifact" as const, botId, artifact };
  });
  if ((records.length ? previous : 0) !== through) throw new Error("Library 事件窗口未覆盖游标");
  return { session, through, records };
}

export class EventCursor {
  session = "";
  through = 0;
  consume(frame: EventWindow, botId: string): { reset: boolean; artifacts: Artifact[] } {
    const same = this.session === frame.session;
    if (same && frame.through < this.through) throw new Error("Library 事件游标回退");
    const first = frame.records[0]?.sequence ?? 0;
    const reset = !same || same && first > this.through + 1 || frame.records.some(row => row.botId === botId && row.kind === "files" && (!same || row.sequence > this.through));
    const artifacts = frame.records.filter(row => row.kind === "artifact" && row.botId === botId && (!same || row.sequence > this.through))
      .map(row => (row as Extract<WindowRecord, { kind: "artifact" }>).artifact);
    this.session = frame.session; this.through = frame.through;
    return { reset, artifacts };
  }
}

export function json(value: unknown): Json {
  return value as Json;
}

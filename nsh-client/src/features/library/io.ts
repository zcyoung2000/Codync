import { Buffer } from "buffer";
import { createHash } from "crypto";
import type { FeatureClient } from "../contracts";
import { CHUNK, MAX_IMAGE, isImage, json, parseArtifact, parseList, record, sameArtifact, sameFile, type Artifact, type FileItem } from "./model";
import { captureLibraryRead } from "./read-state";

export type Guard = () => boolean;
export type Document = { artifact: Artifact; html: string };
export type Picture = { target: FileItem; bytes: Uint8Array; mime: string; width: number; height: number };

export function check(current: Guard, started: number): void {
  if (!current()) throw new Error("Library 目标或请求代次已变化");
  if (Date.now() - started > 60_000) throw new Error("Library 读取达到 60 秒预算；未自动重试");
}

function decoded(value: unknown, size: number, length: number): Uint8Array {
  const reply = record(value);
  if (!Number.isSafeInteger(size) || size < 0 || size > MAX_IMAGE || length < 0 || reply.size !== size || typeof reply.data !== "string"
    || reply.data.length !== 4 * Math.ceil(length / 3) || !/^[A-Za-z0-9+/]*={0,2}$/.test(reply.data)) throw new Error("文件分块 size、offset 或 base64 长度不匹配");
  const bytes = Buffer.from(reply.data, "base64");
  if (bytes.length !== length || bytes.toString("base64") !== reply.data) throw new Error("文件 base64 内容或解码长度无效");
  return bytes;
}

export function chunk(value: unknown, size: number, offset: number): Uint8Array {
  if (!Number.isSafeInteger(offset) || offset < 0 || offset % CHUNK !== 0) throw new Error("文件分块 offset 无效");
  return decoded(value, size, Math.min(CHUNK, size - offset));
}

export async function readDocument(client: FeatureClient, artifact: Artifact, current: Guard): Promise<Document> {
  const started = Date.now();
  parseArtifact(artifact, artifact.botId);
  const binding = captureLibraryRead(client, "readArtifact", artifact.botId);
  const active = () => current() && binding.current();
  check(active, started);
  const value = record(await client.read("readArtifact", { botId: artifact.botId, artifact: json(artifact) }));
  check(active, started);
  const target = record(value.target);
  if (value.integrity !== "sha256" || target.botId !== artifact.botId || target.generation !== binding.generation
    || !sameArtifact(parseArtifact(target.artifact, artifact.botId), artifact)) throw new Error("Artifact 返回目标、版本或完整性契约不匹配");
  const bytes = decoded(value, artifact.size, artifact.size);
  if (createHash("sha256").update(bytes).digest("hex") !== artifact.sha256) throw new Error("Artifact SHA-256 不匹配");
  check(active, started);
  return { artifact, html: new TextDecoder("utf-8", { fatal: true }).decode(bytes) };
}

export function dimensions(bytes: Uint8Array): { mime: string; width: number; height: number } {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const text = (offset: number, length: number) => String.fromCharCode(...bytes.subarray(offset, offset + length));
  let width = 0; let height = 0; let mime = "";
  if (bytes.length >= 24 && bytes[0] === 137 && text(1, 7) === "PNG\r\n\u001a\n" && text(12, 4) === "IHDR") {
    mime = "image/png"; width = view.getUint32(16); height = view.getUint32(20);
  } else if (bytes.length >= 10 && /^GIF8[79]a$/.test(text(0, 6))) {
    mime = "image/gif"; width = view.getUint16(6, true); height = view.getUint16(8, true);
  } else if (bytes.length >= 30 && text(0, 4) === "RIFF" && text(8, 4) === "WEBP") {
    mime = "image/webp";
    const kind = text(12, 4);
    if (kind === "VP8X") {
      width = 1 + bytes[24] + bytes[25] * 256 + bytes[26] * 65536;
      height = 1 + bytes[27] + bytes[28] * 256 + bytes[29] * 65536;
    } else if (kind === "VP8 " && bytes[23] === 157 && bytes[24] === 1 && bytes[25] === 42) {
      width = view.getUint16(26, true) & 0x3fff; height = view.getUint16(28, true) & 0x3fff;
    } else if (kind === "VP8L" && bytes[20] === 47) {
      const packed = view.getUint32(21, true); width = (packed & 0x3fff) + 1; height = ((packed >>> 14) & 0x3fff) + 1;
    }
  } else if (bytes.length >= 4 && bytes[0] === 255 && bytes[1] === 216) {
    mime = "image/jpeg";
    for (let offset = 2; offset + 3 < bytes.length;) {
      if (bytes[offset++] !== 255) throw new Error("JPEG 段无效");
      while (bytes[offset] === 255 && offset < bytes.length) offset++;
      const marker = bytes[offset++];
      if (marker === 217 || marker === 218) break;
      if (marker === 1 || marker >= 208 && marker <= 215) continue;
      if (offset + 2 > bytes.length) break;
      const length = view.getUint16(offset);
      if (length < 2 || offset + length > bytes.length) throw new Error("JPEG 段超出内容边界");
      if ([192, 193, 194, 195, 197, 198, 199, 201, 202, 203, 205, 206, 207].includes(marker) && length >= 8) {
        height = view.getUint16(offset + 3); width = view.getUint16(offset + 5); break;
      }
      offset += length;
    }
  }
  if (!mime || width <= 0 || height <= 0 || width > 12000 || height > 12000 || width * height > 32_000_000) throw new Error("图片格式或像素预算不支持；未交给解码器");
  return { mime, width, height };
}

export async function readFileBytes(client: FeatureClient, target: FileItem, current: Guard): Promise<Uint8Array> {
  if (!Number.isSafeInteger(target.size) || target.size < 0 || target.size > MAX_IMAGE || target.kind === "attachment" && (target.size === 0 || !isImage(target))
    || target.kind === "file" && !target.sha256) throw new Error("只支持 20 MiB 内的可校验 Bot 文件或位图附件");
  const started = Date.now();
  const method = target.kind === "attachment" ? "readUpload" : "readFile";
  const binding = captureLibraryRead(client, method, target.botId);
  const active = () => current() && binding.current();
  check(active, started);
  if (target.kind === "attachment") {
    const value = record(await client.read("readUpload", { botId: target.botId, entryId: target.entryId, uploadId: target.id, name: target.name, size: target.size }));
    check(active, started);
    const source = record(value.target);
    if (value.integrity !== "size-and-chunks-no-server-hash" || source.generation !== binding.generation || source.botId !== target.botId
      || source.entryId !== target.entryId || source.uploadId !== target.id || source.name !== target.name || source.size !== target.size) throw new Error("附件返回目标或无服务器 hash 契约不匹配");
    const bytes = decoded(value, target.size, target.size);
    check(active, started);
    return bytes;
  }
  const list = parseList(await client.read("library", { botId: target.botId }), target.botId);
  check(active, started);
  if (!list.some(item => item.kind !== "artifact" && sameFile(item, target))) throw new Error("Library 文件来源 entry/file/version 已变化");
  const bytes = new Uint8Array(target.size);
  for (let offset = 0; offset < bytes.length || offset === 0 && bytes.length === 0;) {
    check(active, started);
    const value = record(await client.read("readFile", { botId: target.botId, entryId: target.entryId, fileId: target.id, offset }));
    check(active, started);
    const source = record(value.target);
    if (value.integrity !== "chunk-only-verify-whole-file-sha256" || source.entryId !== target.entryId || source.fileId !== target.id
      || source.name !== target.name || source.size !== target.size || source.sha256 !== target.sha256 || source.offset !== offset) throw new Error("Bot 文件分块目标、版本或 offset 不匹配");
    const part = chunk(value, target.size, offset);
    bytes.set(part, offset);
    if (part.length === 0) break;
    offset += part.length;
  }
  if (createHash("sha256").update(bytes).digest("hex") !== target.sha256) throw new Error("Bot 文件 SHA-256 不匹配");
  check(active, started);
  return bytes;
}

export async function readPicture(client: FeatureClient, target: FileItem, current: Guard): Promise<Picture> {
  const bytes = await readFileBytes(client, target, current);
  const size = dimensions(bytes);
  if (!current()) throw new Error("图片目标已切换");
  return { target, bytes, ...size };
}

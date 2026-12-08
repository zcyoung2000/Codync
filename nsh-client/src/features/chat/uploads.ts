import { MAX_FILE_BYTES, MAX_FILES } from "./session";

export interface GrantedFileReader {
  stat(path: string): Promise<{ size: number; isFile(): boolean }>;
  readFile(path: string): Promise<Uint8Array>;
}

export function grantedPath(uri: string): { path: string; name: string } {
  const url = new URL(uri);
  if (url.protocol !== "file:" || (url.hostname && url.hostname !== "localhost") || url.search || url.hash) throw new Error("仅接受本机系统交付的文件 URL。");
  const path = decodeURIComponent(url.pathname);
  const name = path.split("/").pop() ?? "";
  if (!name || path.includes("\0")) throw new Error("系统文件 URL 无效。");
  return { path, name };
}

export async function readGrantedFiles(uris: readonly string[], reader: GrantedFileReader, valid: () => boolean, remaining = MAX_FILES): Promise<File[]> {
  if (uris.length > Math.min(MAX_FILES, remaining)) throw new Error("附件数量超过本条消息剩余名额。");
  const files: File[] = [];
  for (const uri of uris) {
    if (!valid()) throw new Error("聊天目标或草稿已变化，未加入文件。");
    const { path, name } = grantedPath(uri);
    const metadata = await reader.stat(path);
    if (!valid()) throw new Error("聊天目标或草稿已变化，未加入文件。");
    if (!metadata.isFile() || !Number.isSafeInteger(metadata.size) || metadata.size < 0 || metadata.size > MAX_FILE_BYTES) throw new Error(`${name} 不是 20 MiB 内的普通文件。`);
    const bytes = await reader.readFile(path);
    if (!valid()) throw new Error("聊天目标或草稿已变化，未加入文件。");
    if (bytes.byteLength !== metadata.size || bytes.byteLength > MAX_FILE_BYTES) throw new Error(`${name} 在读取期间变化，未加入文件。`);
    files.push(new File([bytes], name));
  }
  return files;
}

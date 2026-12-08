import type { ChatTarget, Upload } from "../features/chat/contracts";
import { MAX_FILE_BYTES, sameTarget } from "../features/chat/session";
import { object, string } from "../features/contracts";
import { sameValue } from "./protocol";
import type { AppStore } from "./store";

export const UPLOAD_CHUNK_BYTES = 384 * 1024;

export async function discardChatUpload(store: AppStore, target: ChatTarget, upload: Upload, current: () => ChatTarget | null): Promise<void> {
  store.tick();
  if (!store.online() || !sameTarget(current(), target)) throw new Error("附件目标已变化，本机暂存未释放。");
  await store.command("dropUpload", { botId: target.botId, generation: String(target.epoch), uploadId: upload.id });
}

export async function stageChatUpload(store: AppStore, target: ChatTarget, file: File, current: () => ChatTarget | null): Promise<Upload> {
  const active = () => { store.tick(); return store.online() && sameTarget(current(), target); };
  if (!store.preparedChat || !active()) throw new Error("当前会话不支持附件暂存或聊天目标已变化。");
  if (!(file instanceof File) || !Number.isSafeInteger(file.size) || file.size < 0 || file.size > MAX_FILE_BYTES || !file.name || file.name.length > 512)
    throw new Error("附件必须是系统交付的 20 MiB 内文件。");
  const identity = store.identity();
  const valid = () => active() && store.identity() === identity;
  const context = { botId: target.botId, generation: String(target.epoch) };
  const ticket = store.submit("beginUpload", { ...context, name: file.name, size: file.size, type: file.type });
  let uploadId = "";
  try {
    const stage = await store.complete(ticket);
    if (stage.command !== ticket.name || stage.generation !== ticket.generation || !sameValue(stage.context, ticket.context)) throw new Error("附件暂存回执身份不匹配。");
    if (stage.ok !== true) {
      store.acknowledge("ackCommand", ticket.id);
      throw new Error(string(object(stage.error).message, "附件尚未暂存。"));
    }
    uploadId = string(stage.uploadId);
    if (stage.kind !== "uploadStage" || !uploadId || stage.chunkLimit !== UPLOAD_CHUNK_BYTES || stage.fileLimit !== MAX_FILE_BYTES) throw new Error("附件暂存契约不匹配。");
    store.acknowledge("ackCommand", ticket.id);
    const deadline = Date.now() + 120_000;
    let offset = 0;
    do {
      if (!valid() || Date.now() >= deadline) throw new Error("附件目标已变化或暂存超时；未加入草稿。");
      const length = Math.min(UPLOAD_CHUNK_BYTES, file.size - offset);
      const bytes = new Uint8Array(await file.slice(offset, offset + length).arrayBuffer());
      if (!valid() || bytes.byteLength !== length || Date.now() >= deadline) throw new Error("附件读取期间目标或文件已变化。");
      const result = object(await store.uploadChunk({ ...context, uploadId, offset }, bytes));
      const done = offset + length === file.size;
      if (!valid() || result.sessionId !== ticket.sessionId || result.generation !== ticket.generation || !sameValue(result.context, ticket.context)
        || result.uploadId !== uploadId) throw new Error("附件分块返回的目标身份不匹配。");
      if (result.ok !== true) throw new Error(string(object(result.error).message, "附件上传未确认；不会自动重试。"));
      if (result.botId !== target.botId || result.offset !== offset + length) throw new Error("附件分块确认长度不匹配。");
      if (result.done !== done) throw new Error("附件完成状态与分块长度不匹配。");
      if (done) {
        const attachment = object(result.attachment);
        if (attachment.id !== uploadId || attachment.name !== file.name || attachment.size !== file.size || attachment.type !== file.type) throw new Error("Host 附件证明与原文件不匹配。");
        return { id: uploadId, name: file.name, size: file.size, type: file.type };
      }
      if (result.attachment !== null) throw new Error("附件尚未完成却返回了发送凭据。");
      offset += length;
    } while (offset < file.size);
    throw new Error("附件暂存未完成。");
  } catch (error) {
    if (uploadId) void store.command("dropUpload", { ...context, uploadId }).catch(() => {});
    throw error;
  }
}

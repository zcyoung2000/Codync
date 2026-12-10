import type { Attachment, EntryTarget, FilePreview } from "./contracts";
import { previewValid } from "./model";

let latestWrite = 0;
let pendingWrite: Promise<void> = Promise.resolve();

export async function copyVerifiedImage(
  preview: FilePreview,
  entry: EntryTarget,
  file: Attachment,
  current: () => boolean,
  write: (src: string) => Promise<void>,
): Promise<boolean> {
  if (!current() || preview.kind !== "image" || !previewValid(preview, entry, file) || !preview.src) return false;
  const request = ++latestWrite;
  await pendingWrite;
  if (request !== latestWrite || !current()) return false;
  const writeResult = write(preview.src);
  pendingWrite = writeResult.catch(() => undefined);
  await writeResult;
  return true;
}

export async function copyChatText(text: string, write: (text: string) => Promise<unknown>): Promise<{ accepted: boolean; result?: unknown }> {
  const request = ++latestWrite;
  await pendingWrite;
  if (request !== latestWrite) return { accepted: false };
  const writeResult = write(text);
  pendingWrite = writeResult.then(() => undefined, () => undefined);
  return { accepted: true, result: await writeResult };
}

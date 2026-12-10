import { expect, test } from "nsh/test";
import type { Attachment, EntryTarget, FilePreview } from "../../src/features/chat/contracts";
import { copyChatText, copyVerifiedImage } from "../../src/features/chat/copy-image";

const entry: EntryTarget = { id: "message-1", botId: "bot-1", seq: 4 };
const file: Attachment = { id: "image-1", name: "picture.png", size: 12, kind: "attachment" };
const image: FilePreview = { target: entry, fileId: file.id, verified: true, kind: "image", src: "data:image/png;base64,aGVsbG8=" };

test("copies only the verified image preview for the exact current entry and file", async () => {
  const writes: string[] = [];
  const copied = await copyVerifiedImage(image, entry, file, () => true, async src => { writes.push(src); });
  expect(copied).toBe(true);
  expect(writes).toEqual([image.src]);
});

test("rejects stale identity, text previews and malformed image sources without writing", async () => {
  const writes: string[] = [];
  const write = async (src: string) => { writes.push(src); };
  expect(await copyVerifiedImage(image, entry, file, () => false, write)).toBe(false);
  expect(await copyVerifiedImage({ ...image, fileId: "other" }, entry, file, () => true, write)).toBe(false);
  expect(await copyVerifiedImage({ ...image, verified: false } as unknown as FilePreview, entry, file, () => true, write)).toBe(false);
  expect(await copyVerifiedImage({ ...image, src: "https://example.invalid/image.png" }, entry, file, () => true, write)).toBe(false);
  expect(await copyVerifiedImage({ ...image, kind: "text", src: undefined, text: "no image" }, entry, file, () => true, write)).toBe(false);
  expect(writes).toEqual([]);
});

test("a newer text copy overtakes queued image and text writes", async () => {
  const writes: string[] = [];
  let release!: () => void;
  const firstText = copyChatText("older text", async text => {
    writes.push(text);
    await new Promise<void>(resolve => { release = resolve; });
  });
  await new Promise<void>(resolve => setTimeout(resolve, 0));
  const queuedImage = copyVerifiedImage(image, entry, file, () => true, async src => { writes.push(src); });
  const latestText = copyChatText("newer text", async text => { writes.push(text); return "written"; });
  release();
  const [, imageResult, latestResult] = await Promise.all([firstText, queuedImage, latestText]);
  expect(imageResult).toBe(false);
  expect(latestResult).toEqual({ accepted: true, result: "written" });
  expect(writes).toEqual(["older text", "newer text"]);
});

test("closing the preview before a queued clipboard write prevents that write", async () => {
  const writes: string[] = [];
  let release!: () => void;
  let current = true;
  const firstWrite = copyChatText("in flight", async () => {
    await new Promise<void>(resolve => { release = resolve; });
  });
  await new Promise<void>(resolve => setTimeout(resolve, 0));
  const pendingImage = copyVerifiedImage(image, entry, file, () => current, async src => { writes.push(src); });
  current = false;
  release();
  const [, copied] = await Promise.all([firstWrite, pendingImage]);
  expect(copied).toBe(false);
  expect(writes).toEqual([]);
});

test("serializes newer image writes after the image already being written", async () => {
  const writes: string[] = [];
  let release!: () => void;
  const firstCopy = copyVerifiedImage(image, entry, file, () => true, async src => {
    writes.push(src);
    await new Promise<void>(resolve => { release = resolve; });
  });
  await new Promise<void>(resolve => setTimeout(resolve, 0));
  const secondImage = { ...image, src: "data:image/png;base64,d29ybGQ=" };
  const secondCopy = copyVerifiedImage(secondImage, entry, file, () => true, async src => { writes.push(src); });
  release();
  await Promise.all([firstCopy, secondCopy]);
  expect(writes).toEqual([image.src, secondImage.src]);
});

# Native Library Bot-file save

This is a local native save capability for the official Library `FileRow`. It is separate from Artifact Save as HTML and Artifact open-in-browser. It adds no Host mutation, generic `writeFile`, caller path, shell command, or renderer-owned file bytes.

## Official behavior and scope

At the reviewed official Electron source commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`, `LibraryView.tsx` passes the exact `entryId` and `SharedFile` to `FileDownloads.save`. The official flow validates the metadata, calls `files.begin(file)` to show the system save dialog and create a private partial, sequentially reads `HostClient.readFile(entryId,file.id,offset)`, decodes exact-size chunks, writes sequential offsets, and calls `files.finish`; `finally` calls idempotent `files.cancel`. The sink hashes incrementally, requires the full expected byte count and SHA-256, syncs and closes the partial, then renames it atomically. Cancellation, a failed write or renderer retirement removes the partial. The main-process handle is bound to the originating renderer and is cancelled when that renderer is destroyed.

Native uses the same order and sink invariants while retaining existing Host `readFile` authorization. The current native maximum is 20 MiB (not Electron's 100 MiB `FILE_LIMIT`), with 384 KiB chunks; larger files fail closed before the picker. Empty files still perform one offset-zero read and verify the SHA-256 of empty bytes. Only a Library `kind:'file'` target or an exact current final Bot-authored main-chat file is eligible. Attachments, artifacts, arbitrary file IDs, user uploads, and unloaded thread entries are not accepted. A Library-only read must begin at offset zero and uses the existing exact-entry/file authorization cache; selection, history generation, Library-update invalidation and expiry continue to apply.

## API

```ts
type BotFileSaveRequest = {
  requestId: string; // caller-created UUID, single-use per Session
  botId: string;
  generation: string; // current Session.poll().generation
  entryId: string;
  file: { id: string; name: string; size: number; sha256: string };
};

session.saveBotFile(body: BotFileSaveRequest): Promise<BotFileSaveResult>;
session.cancelBotFileSave(requestId: string, generation: string): boolean;

type BotFileSaveResult = {
  method: 'saveBotFile';
  sessionId: string;
  requestId: string;
  generation: string;
  botId: string;
  entryId: string;
  fileId: string;
  outcome: 'saved' | 'cancelled' | 'failed';
  target?: { botId: string; entryId: string; fileId: string; name: string; size: number; sha256: string };
  fileName?: string; // sanitized suggestion only; never a path
  reason?: 'userCancelled' | 'requestCancelled' | 'sessionClosed' | 'scopeChanged';
  context?: {
    online: boolean;
    historyGeneration: string;
    selectedBot: string | null;
    selectedThread: { botId: string; taskId: string; threadId: string } | null;
  };
  error?: {
    code: 'read' | 'targetChanged' | 'integrity' | 'dialogUnavailable' | 'permissionDenied' |
      'destinationUnavailable' | 'unsupported' | 'targetConflict' | 'invalidDestination' |
      'temporaryFileUnavailable' | 'filesystem';
    message: string;
  };
};
```

The generated declarations are opaque JSON at this boundary:

```ts
export declare class Session {
  saveBotFile(body: unknown): Promise<unknown>;
  cancelBotFileSave(requestId: string, generation: string): boolean;
}
```

`file` is the official FileRow's `SharedFile` metadata, not proof by itself. Native validates the exact object, UUID, safe name, lowercase 64-character SHA-256, and integer size `0..20 MiB`; after the picker it re-reads `library {botId}` and requires exactly one matching `kind:'file'` row with the same `entryId` and full metadata before reading any bytes. It then compares the complete metadata against every native `readFile` chunk target. Native uses only the existing `library {botId}` and `readFile {entryId,fileId,offset}` Host methods through normal scoped Session/request/context envelopes; it does not add a Host method or include `requestId` in Host bodies. The picker suggests a portable version of `file.name` using the official `saveName` rules; the selected absolute path never crosses into TSX.

The successful `target` is the exact validated file identity and metadata; `fileName` is only the sanitized suggestion. Neither represents the selected path. `outcome:'saved'` is returned only after the full SHA-256 passes, the partial is synced and closed, the captured main-chat context is rechecked under the Session commit fence, and atomic rename returns success. There is no retained `poll()` receipt; if a caller loses the Promise after rename, the outcome is ambiguous and must not be retried automatically.

## Identity, bounds and data path

1. The request is exact-schema and IDs are single-use per `Session`; only one Bot-file save can be active in that Session, with at most 4096 distinct request IDs. Admission requires the current online selected Bot, matching decimal Session generation, and no selected thread. Session ID is obtained natively and cannot be supplied by the caller.
2. `pick_save_path(SaveDialog)` is invoked only after an explicit `saveBotFile` call and before Host file reads, matching official `FileDownloads.save`. A user cancellation returns `cancelled/userCancelled` and no partial is created. After the picker, a fresh existing `library` read must prove exactly one canonical `kind:'file'` row matching the FileRow metadata. Then the native bridge calls existing `readFile` sequentially from offset zero in chunks of at most 384 KiB. The exact Session, generation, Bot, main-chat context, request body, target metadata and expected chunk length are checked before bytes can be written. Host/Library qualification and invalidation remain governed by [`library-file-read-contract.md`](library-file-read-contract.md).
3. At most one 20 MiB file is streamed at a time by this API. Native writes each accepted chunk to a unique same-directory partial created with `create_new` and mode `0600` on Unix; it keeps no second whole-file buffer. Every byte contributes to the native SHA-256 and sequential offset. A gap, duplicate, changed target, malformed base64, short/long chunk, total-size mismatch, or full-hash mismatch fails and removes the partial.
4. The complete partial is `sync_all`'d and closed before commit. Cancellation and rename serialize through the operation commit mutex; the captured session/Bot/generation/context is validated with `with_main_context` immediately around rename. If cancellation or scope change wins, no destination rename occurs and the old destination is preserved. Only rename success marks the operation committed and permits a saved receipt.

Native error replies do not include OS paths or raw platform error strings. Request/schema/queue/session/selection errors can reject admission synchronously. After admission, file read failures return `error.code:'read'`, target mismatch `targetChanged`, incomplete or bad SHA `integrity`, picker failure `dialogUnavailable`, and filesystem failures use the listed coarse codes. `pick_save_path` platform availability is reported as a dialog failure; this contract does not claim every OS/filesystem supports atomic replacement. The save dialog supplies overwrite confirmation. If `rename` cannot replace the selected target on a platform, the operation fails (`targetConflict` where the OS reports `AlreadyExists`) and does not delete the old file to simulate replacement.

## Cancellation and lifecycle limits

- `cancelBotFileSave(requestId,generation)` is fenced to this Session and exact active request. It returns `true` when cancellation is accepted before commit, including repeated cancellation; this is not a terminal receipt. It returns `false` for a mismatch, absent/finished request, or after commit has started/finished. A later Promise result, not the boolean, identifies the terminal outcome.
- Explicit cancellation and native Future drop prevent later reads/writes/rename and RAII removes any partial. `PendingRead.wait_cancellable` observes cancellation within its polling interval; a synchronous Host read already executing can continue until the existing per-request deadline (20 seconds), but its late result is discarded and no next chunk is scheduled.
- NSH 0.8.0 `pick_save_path(SaveDialog)` returns an awaitable answer but exposes no `DialogCloser`. Explicit cancellation cannot promise immediate dialog dismissal. If the Future is dropped while the picker is pending, cancellation prevents file creation, but the picker may remain open and this operation slot remains fail-closed until Session disposal because the dropped Future cannot consume the answer. If explicit cancellation occurs while the Future remains alive, the slot releases after the picker answer returns and is discarded.
- Session close cancels the active operation and closes the existing bridge. UI unmount or component cancellation is not automatically tied to this native Future; TSX must call the explicit cancel method for its matching request, and must not interpret cancellation admission as completed cancellation.
- Cancellation after rename has begun waits behind the commit fence. If rename wins, the call returns `false` after commit; if the Future/Promise is dropped after rename, the caller may lose the receipt. Do not automatically repeat the save.

## Source and verification boundaries

- Official behavior evidence: `official-electron/apps/desktop/src/renderer/views/library/LibraryView.tsx` (FileRow identity), `renderer/store/file-downloads.ts` (begin/read/write/finish/finally-cancel), `main/file-sink.ts` (sequential chunks, complete SHA, sync, rename, partial cleanup), `main/file-saves.ts` (save dialog, renderer ownership and destroy cleanup), and `shared/files.ts` (100 MiB official limit, 384 KiB chunks, validation and `saveName`). Reviewed checkout: `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`.
- Native implementation uses only the existing NSH 0.8.0 `pick_save_path(SaveDialog)` and `blocking` APIs plus current native `readFile`; it does not start Host/Remote, access Keychain, broaden permissions, or alter TSX.
- Local Rust tests cover exact request/target/chunk validation, size ceiling, name sanitization, streamed SHA/atomic replacement, empty files, cancellation/partial cleanup and one-active/single-use request fencing. Tests do not open an actual OS dialog, call Host/Remote, verify renderer/window disposal, or establish cross-platform overwrite behavior.

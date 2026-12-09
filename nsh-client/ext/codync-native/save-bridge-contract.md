# Native Library Artifact Save

This native-only Session seam saves the newest verified HTML bytes of one official Library artifact to a path chosen in NSH's system save dialog. It ports the official desktop flow without exposing a filesystem path, arbitrary write primitive, Host route, or renderer-owned byte payload. This increment is based on native parent `c0d8db67d0990f1bb87508e3c50c446f54ca8413`; its exact changed-path set is recorded in the stage handoff.

## API

```ts
type SaveArtifactRequest = {
  requestId: string; // caller-created UUID, single-use per Session
  botId: string;
  generation: string; // current Session.poll().generation
  artifact: {
    id: string;
    botId: string;
    entryId: string | null;
    title: string;
    size: number;
    sha256: string;
    createdAt: number;
    updatedAt: number;
    rev: number;
  };
};

session.saveArtifact(request): Promise<SaveArtifactResult>;
session.cancelArtifactSave(requestId, generation): boolean;

type SaveArtifactResult = {
  method: 'saveArtifact';
  sessionId: string;
  requestId: string;
  generation: string;
  botId: string;
  artifactId: string;
  outcome: 'saved' | 'cancelled' | 'failed';
  reason?: 'userCancelled' | 'requestCancelled' | 'sessionClosed' | 'scopeChanged';
  fileName?: string; // safe suggested name only; never a path
  context?: {
    online: boolean;
    historyGeneration: string;
    selectedBot: string | null;
    selectedThread: { botId: string; taskId: string; threadId: string } | null;
  };
  error?: { code: string; message: string };
};
```

Generated binding example (JSON values are opaque in this extension):

```ts
export declare class Session {
  saveArtifact(body: unknown): Promise<unknown>;
  cancelArtifactSave(requestId: string, generation: string): boolean;
}
```

The caller creates a UUID before calling `saveArtifact`, and uses the same exact `requestId` and `generation` with `cancelArtifactSave`. A request ID cannot be reused in that Session. `cancelArtifactSave` returning `true` means cancellation was accepted before the atomic commit fence; it is not a terminal save result. `false` means the target is absent, mismatched, already committed or could not be cancelled. The terminal receipt distinguishes `requestCancelled` from `sessionClosed`. Neither admission nor cancellation admission is reported as `saved`.

## Sequence and fences

1. Validate the exact request shape, UUIDs, owner equality, supported metadata fields and nonzero artifact size at most 5 MiB. Reserve one save slot per Session and one of the existing eight bounded read slots. Refuse a second concurrent save and refuse after 4096 distinct request IDs in one Session.
2. Call only the existing `Session.read('readArtifact', {botId,generation,artifact})`. That typed Host read validates exact Library membership before and after fetching, reads at most 384 KiB per Host chunk and verifies the whole SHA-256. No save dialog appears before the complete bytes and integrity have been checked.
3. Receive the read envelope through the exact one-shot `PendingRead` channel for its native read request; the outer save receipt separately carries the caller UUID `requestId`. Validate the read `sessionId`, `generation`, `botId`, `context`, method, exact request and returned target. Require the same online selected Bot, unchanged Runtime history generation, and no selected work thread before showing the picker, again after it returns, and at every write/commit boundary.
4. Suggest a sanitized `<title>.html` filename and an HTML filter to `pick_save_path(SaveDialog)`. The caller cannot choose a directory, name, extension or absolute path. User cancellation is a terminal `cancelled/userCancelled` result and creates no file.
5. Write only to a unique `create_new` partial file in the chosen destination directory, mode `0600` on Unix. Verify the expected bytes and SHA again, write all bytes, `sync_all`, and recheck cancellation and the Session/selection fences. The final rename runs while the bridge admission fence is held, so a concurrent Bot/thread selection or Session close cannot slip between that last context check and the commit. Only after rename returns successfully does the result say `saved`. Any earlier error removes the partial and preserves the prior destination.

The commit mutex serializes explicit cancellation and Future drop against rename. If cancellation wins, no destination write occurs. If rename wins, cancellation returns `false`; for Future drop, the drop waits for the already-started atomic rename to finish and cannot roll it back. This is a local file operation, not a Host mutation receipt or durable journal. If the native Future is dropped after the rename but before the caller consumes its result, the caller may not observe the terminal receipt; it must not automatically retry, and may ask the user to inspect the chosen destination.

## Cancellation and picker limitation

Dropping the native Future before the picker sets the operation cancellation token, cancels a waiting `PendingRead`, and prevents the picker or any later file output. The cancellable wait checks every 25 ms and returns without retry; dropping `PendingRead` marks its worker job cancelled. An already in-flight synchronous Host call cannot be interrupted by this waiter and may run to its existing deadline; the worker discards the result, sends no later chunk, and releases the bounded read permit when that worker exits. If a blocking write has started, Future drop competes on the same commit mutex as rename: if drop wins, no destination write occurs and the private partial is cleaned; if rename already owns the fence, it completes before drop returns and the caller receives no receipt. That lost receipt is ambiguous and must not trigger an automatic retry.

`pick_save_path(SaveDialog)` in NSH 0.8.0 returns `Answer<Result<Option<PathBuf>, String>>`; unlike `DialogAnswer`, it provides no `DialogCloser` or other API to actively dismiss the platform save panel. The Future cannot guarantee immediate panel closure if it is dropped while that panel is open. In that case the operation is cancelled and can never write; because the dropped Future cannot consume the eventual picker answer, its Session save slot remains fail-closed until the Session is disposed, even if the panel is later dismissed. Explicit `cancelArtifactSave` marks cancellation but likewise cannot force-close the displayed panel; while its Future remains alive, the eventual result is discarded and the slot is released. Do not claim the panel closed or cancellation completed merely from the boolean return.

## Limits, overwrite and errors

- Artifact bytes: 1 byte through 5 MiB; complete verified bytes are held in memory, bounded by the existing eight-read Session limit and one active save per Session.
- Host reads: existing 384 KiB chunks, existing 20-second read deadline, existing read worker and 16 MiB transport ceiling; this adds no Host endpoint or network startup.
- Save request IDs: UUID, single-use per Session; at most 4096 distinct IDs per Session. Receipts are returned only to the promise and are not retained in `poll()`.
- Overwrite: the native save panel is responsible for obtaining the user's path and showing platform overwrite confirmation. On platforms/filesystems where atomic rename replaces the destination (including the supported POSIX path), only a fully synced partial replaces it. If the platform refuses replacement, the old file is preserved and the result is failed (`targetConflict` or a classified filesystem error); the implementation never deletes an existing destination before rename to simulate replacement. Cross-platform overwrite parity is not yet runtime-verified.
- Cancellation after task/Future drop has no returned receipt by definition; no `notSent` fiction, retry or write is allowed. A post-rename lost response is caller-ambiguous and is not reconciled automatically.

Native error codes are deliberately coarse and never contain an absolute path: `read`, `integrity`, `dialogUnavailable`, `permissionDenied`, `destinationUnavailable`, `unsupported`, `targetConflict`, `invalidDestination`, `temporaryFileUnavailable`, and generic `filesystem`. User cancellation and request/session cancellation use the `cancelled` outcome with a reason, not an error. Platform-specific OS error strings are not surfaced.

## Source evidence and non-goals

- Official Electron flow: `official-electron/apps/desktop/src/renderer/store/artifacts.ts` reads newest bytes and SHA before calling `files.begin`, writes sequential file bytes, then `files.finish`, with `files.cancel` in `finally`.
- Official safe sink: `official-electron/apps/desktop/src/main/file-saves.ts` binds save handles to one renderer owner and cancels on renderer destruction; `official-electron/apps/desktop/src/main/file-sink.ts` uses a private partial, complete hash/offset checks, file sync and rename; `official-electron/apps/desktop/src/shared/files.ts` bounds metadata and sanitizes the suggested name.
- NSH 0.8.0 API: `nsh-core/src/element/ambient.rs::pick_save_path` documents that the picker returns a path and does not create a file; `nsh-core/src/file_dialog.rs::SaveDialog` supplies title, button label, file name and filters; `nsh-core/src/element/task.rs::Answer<T>` is awaitable but has no save-picker closer. `nsh-core/src/element/ambient.rs::blocking` supplies the bounded off-engine-thread file operation path.
- Artifact bytes are inert HTML. This API only saves bytes; it does not open, execute, preview or render them.
- No general `writeFile`, arbitrary path, byte upload, clipboard, open-in-browser, Remote, Host startup, Keychain or account API is added. `nsh.json` and the TSX owner tree are unchanged. TSX must invoke this seam only from an explicit user action and must bind its request ID to the originating Session/Bot/epoch.

Local verification completed: `cargo test --offline -p codync-native --lib` passed 8 tests, including filename/request validation, single-active-save/ID fencing, atomic replacement, explicit cancellation and Future-drop no-write; `cargo test --offline -p codync-nshm --lib pending_read_cancellation_tests::cancellable_wait_releases_an_unanswered_read_permit` passed 1 targeted test. The ignored `official-electron` source path was temporarily linked read-only from its clean `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b` checkout for compilation and the link was removed afterward. No Host, Remote, picker UI or cross-platform overwrite operation was run; the tests do not establish real picker behavior or platform overwrite parity.

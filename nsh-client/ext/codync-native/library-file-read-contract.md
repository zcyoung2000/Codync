# Native Library Bot-file reads

This contract adds Library-row eligibility to the existing `readFile` read only. That read seam does not add a save, filesystem, path, arbitrary Host-route, or `openInBrowser` capability. The separate native Bot-file save API is frozen in [`bot-file-save-contract.md`](bot-file-save-contract.md).

## Official source behavior

- Electron `LibraryView.tsx` renders a Bot `FileRow` with the exact `entryId` and `SharedFile`; its download uses `FileDownloads.save(client, entryId, file)`.
- `FileDownloads.save` validates the file, begins the platform file sink, calls `HostClient.readFile(entryId,file.id,offset)` sequentially from offset zero, verifies each chunk's expected length, and asks `FileSink.finish` to check the complete SHA-256 before rename. Cancellation prevents later chunks and discards late replies; store retirement cancels its jobs.
- `host/src/chat/library.rs` produces `{items:[{kind:'file',at,entryId,file}]}` from the Bot's latest 500 file-bearing messages. `host/src/api/files.rs` accepts `{entryId,fileId,offset}` and requires a final agent entry, author equal to that entry's Bot, an undeleted Bot, and the exact file ID in that entry. It returns `{data,size}`; the file store serves up to 384 KiB per chunk.
- Official desktop `FILE_LIMIT` is 100 MiB. This native bridge intentionally retains its existing and task-approved 20 MiB maximum; larger files fail closed and are never truncated as success.

## Frozen API

No public method or request-shape change is required. The injected native session continues to use:

```ts
session.read('readFile', {
  botId,
  generation,
  entryId,
  fileId,
  offset,
})
```

The body is exact: `generation` is the current native selection epoch as a decimal string; `botId` is the selected owner; `entryId` and UUID `fileId` identify the published Bot file; `offset` is a nonnegative integer no greater than 20 MiB and aligned to 384 KiB. No extra metadata, path, URL, `uploadId`, or caller-supplied SHA is accepted. The Host wire remains exactly `{entryId,fileId,offset}`; `botId` is not added to that Host body.

Successful outer `read()` identity remains the existing `{sessionId,generation,requestId,method,botId,context,request,ok:true,value}` envelope. `value` is one Host chunk plus native target metadata:

```ts
{
  data: string,
  size: number,
  target: { entryId: string, fileId: string, name: string, size: number, sha256: string, offset: number },
  integrity: 'chunk-only-verify-whole-file-sha256'
}
```

`target` is projected from the exact validated file metadata, not caller-provided display values. Native validates chunk bounds/size but deliberately does not claim whole-file SHA verification. The caller must preserve the target across every chunk, assemble from offset zero without gaps/duplicates, and verify the full bytes against `target.sha256` before use. A chunk success is not a whole-file integrity result.

## Eligibility and bounded authorization

1. A target found in the current loaded main-chat or selected-thread entry keeps the existing behavior and dedicated shared-file worker. The entry must remain a final Bot-authored message with the exact shared file; user uploads are not Bot files.
2. A main-chat target not in the loaded message projection is authorized only when `offset === 0` and a fresh official `library {botId}` response has exactly one `kind:'file'` row matching both `entryId` and `file.id`. `kind:'attachment'`, artifacts, a row for another entry, duplicate rows, malformed/oversized lists, and files over 20 MiB are refused. The parsed file requires a UUID, valid SHA-256, supported size and the Host `chat/files.rs::name` restrictions: 1–200 UTF-8 bytes; `.`, `..`, slash, backslash, colon and control characters are rejected.
3. The native worker retains at most 16 such exact targets for 60 seconds so subsequent sequential chunks do not refetch the entire Library list. A target is bound to Session/selected Bot, Runtime history generation, entry/file IDs, and the `libraryUpdates` session/sequence observed at authorization. Selection/thread changes, a Library update/resync, expiry, eviction, or Session close invalidates it. A nonzero-offset Library-only read without a current authorization is rejected; restart explicitly at offset zero. There is no success cache for bytes and no automatic retry.
4. The list lookup proves the UI row still belongs to the selected Bot's canonical Library. Host `readFile` remains the final authority for exact entry/file association and the actual bytes. Native never constructs a local path or reads an arbitrary caller path. Thread entries still require the currently loaded selected-thread entry; the main Bot Library is not used to authorize a thread file.

The c39 adapter can keep its existing chunk request and target comparison. Its read capability marker should distinguish the expanded behavior (for example `library-entry-chunks-v1`); it must retain the existing whole-file SHA verification and stop scheduling chunks after its current target guard fails. Empty files are valid native Host files and can be read as an offset-zero empty chunk; UI consumers may decide whether their specific display/save action supports them.

## Errors, capacity and cancellation

- Exact-schema, invalid UUID/offset, offline/selection mismatch, closed Session, queue saturation and the existing eight-read-slot limit are admission errors; no file read is dispatched when rejected at admission.
- Catalog/eligibility/Host/HTTP/response/changed-target errors are asynchronous `read()` failures with `ok:false` and `error.code:'read'`. The bounded message describes the refusal; no stale cached bytes are substituted.
- The 20 MiB file limit and 384 KiB chunk limit are hard. Host response size/base64/chunk length must match the authorized file target. No truncation is accepted.
- There is no native `begin/finish/cancel` transfer API or per-file cancel receipt. TSX cancellation must stop issuing later chunk reads and ignore replies after its `current()` guard fails. Native checks Session, Bot, generation and target before/after the request; the shared-file worker has a 20-second per-chunk deadline and discards a late/cancelled consumer result.
- The Rust bridge's `PendingRead` drop marks its permit cancelled, but the exported `Session.read()` currently waits through `blocking(pending.wait())` without wiring a cancellation handle. Therefore JS Promise/component disposal is **not** a guaranteed immediate abort of the in-flight Host call. Do not claim it closes the request or auto-retry it. The in-flight bounded request can finish up to its deadline; stale results are discarded. Closing the Session invalidates its work and clears target leases.
- This read contract is read-only: it has no destination path or partial file to clean up. The separate Bot-file save seam streams this `readFile` channel through a native-only partial sink and is defined in [`bot-file-save-contract.md`](bot-file-save-contract.md).

## Native implementation and tests

Implementation reuses `nshm/src/bridge/reads.rs`, `nshm/src/bridge/library.rs`, and the bounded worker in `nshm/src/shared_files.rs`. Regression source covers exact FileRow qualification, rejects attachments/duplicates/bad metadata, exercises the existing Host wire for a Library-only entry, verifies subsequent chunks reuse bounded authorization, and checks stale target fencing. The tests use local fixtures only; no production Host or Remote endpoint is called.

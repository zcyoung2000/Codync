# Native chat increment after Session feature stage

This supplements contract.md and feature-contract.md. Its base is frozen native tree `a9616acf44afa7aa2984d782281e2d80f530c176`. It does not replace the earlier Session patch. Only `nshm/**` and `ext/codync-native/**` belong to this increment. The native owner retains ownership for Remote work.

## Projection and admission

`poll().snapshot.bots[].config.work[]` preserves official boolean `talk` and `talkFiles` exactly. Missing, null or malformed permissions remain absent; callers must not treat them as permission. A selected task thread requires exact owner/task/thread association and `talk === true` to send; adding files also requires `talkFiles === true`. These checks run on the native command worker and again before a prepared thread send reaches HTTP. Main Bot chats use their actual selected owner, not a fabricated work row.

Messages, threadMessages and traceMessages expose `rev: number|null`. This is official **top-level Entry.rev**, a global sync change revision, not `data.rev` and not a content hash. Missing/negative/malformed rev becomes null. Even a truncated row retains its true revision. Null is absence of evidence: never manufacture canonical/freshRead evidence from it. No history/SSE state machine or reaction protocol was changed.

## File staging without paths

1. `command('beginUpload', {botId,generation,name,size,type})` reserves a native stage. Wait for its retained command result (`ok:true,kind:'uploadStage',uploadId,chunkLimit:393216,fileLimit:20971520`), then `ackCommand` that command. Admission alone is not stage creation and neither means uploaded.
2. TSX checks `File.status`, `File.size <= 20 MiB`, and holds the captured chat target/epoch. Use the official `File.slice(offset,end).arrayBuffer()`, then `new Uint8Array(...)`. Never obtain or invent a filesystem path. Issue one chunk at a time with `await session.uploadChunk({botId,generation,uploadId,offset},bytes)`. The official NSH Vec<u8> conversion is a Uint8Array copy in the call; TSX must slice before crossing the bridge. Native rejects buffers larger than 384 KiB; no whole-file base64 is accepted. The framework's value conversion occurs before native argument validation, so this is a bounded application transport, not a sandbox against hostile custom JS that deliberately passes an enormous Uint8Array.
3. Each call returns a Promise with `{ok,sessionId,generation,context,botId,uploadId,offset,done,attachment}` or an explicit upload error. All network/base64 processing is on one fixed upload worker, separate from the engine and chat command loop. `attachment` is null until the final exact Host proof `{id,name,size}` is validated; the final public `{id,name,size,type}` uses caller MIME solely as display metadata. The Host protocol is `upload {botId,taskId?,uploadId,name,offset,data,done}`. No raw upload method is exposed through `api`.
4. `uploadId` is native-generated, Session-owned and bound to generation plus captured owner/task/thread/history. It is **not** Agent fileId, Library artifactId, or a local path. Late results after a selection/Runtime history change are refused without becoming sendable. Any post-dispatch error or malformed proof invalidates the stage; no retry, resume, or resend is automatic.
5. Limits: at most 8 stages, 20 MiB/file, 40 MiB total declared staged bytes, 4 queued chunks, one HTTP chunk in flight, at most 8 combined read/upload consumers, 20 seconds total queue+HTTP deadline/chunk and 120 seconds absolute stage lifetime. An empty file requires exactly one zero-byte final chunk. Offsets are strictly sequential; duplicate offsets are refused natively. Work is Session-local. Close rejects new work, cancels queued chunks before credentials/HTTP, clears stages, and allows an already issued HTTP request to end within its deadline. Abandoned consumers release their permit; staged metadata is bounded and expires. Native never buffers an entire file.
6. `command('dropUpload',{botId,generation,uploadId})` releases an unused non-in-flight local stage. A successful send admission consumes completed stages once. The official Host has no upload-removal route in the inspected dispatch: discarding/expiry/close does **not** claim to erase partial Host upload data. No unlink path or invented endpoint is exposed.

For Chat Conversation.stageUpload, return Upload only after `done:true`, exact matching response session/generation/context and `ok:true`. Recheck the adapter's captured target before inserting into its draft. A thrown Promise or `ok:false` is failure, never an upload cache hit. `dropUpload` is optional best-effort local release; it cannot claim a Host delete.

## Prepared sends and quotes

`command('send',{botId,generation,text,files?:string[],reply?:ReplyQuote|null})` accepts at most eight native completed upload IDs. `files` contains Upload.id values, not raw arbitrary Host IDs and not file metadata. Empty text is supported only with a completed staged file. All upload IDs must belong to this exact Session/context and are consumed once. A pending Unknown send for this destination blocks another send until the existing explicit exact-entry/nonce confirmation resolves it.

Main chat replies require a loaded, nonremoved entry belonging to that same Bot. For `part:true`, `reply.text` must be a nonempty substring of the actual entry text, at most 4096 bytes. Native forwards only `replyTo:entryId` and optional `replyPart`; the official Host constructs/verifies author/text itself. Caller author/artifact fields are never sent as authority. Official task-thread send rejects quotes and calls; native rejects a thread quote explicitly rather than dropping it. TSX keeps its draft on refusal.

Prepared sends use the existing serial Runtime dispatch, nonce generation and persisted send receipts. There is no new send HTTP path or automatic retry. Enqueued/runtimeId means dispatch admission; map `snapshot.sendReceipts` by that ID and original target before returning a SendReceipt. A verified exact canonical user entry must match destination and clientNonce, else this new prepared path remains Unknown (unless exact SSE already proved that nonce). Unknown cannot be ACKed or turned into success by a projection, cache or a new selection. Runtime receipts retain the original destination through later Bot/thread switches.

## Card actions and queue controls

Use the existing tracked feature action seam:

`command('api',{generation,method,body,label})`

Common body: `botId` is the selected owner Bot; `taskId` must be omitted for main chat and must equal the selected task in a thread; `entryId` and numeric `seq` identify the loaded entry; `expectedRev` is required iff its current official rev is present, and must equal it exactly. Missing/null rev is not fresh-read evidence. Unknown keys are rejected. The bridge-only seq/expectedRev are removed from the explicitly constructed official body, not silently forwarded as Host semantics.

| App action | Native method | Extra body | Native conditions and official wire |
| --- | --- | --- | --- |
| permission | respondPermission | optionId:string or explicit null for denial | Current pending permission, exact optionId in data.options, no connectionRequest; wire `{entryId,optionId}`. Connection approvals belong to Remote and are refused here. |
| decision | respondDecision | option:string | Current pending decision and exact data.choices membership; wire `{entryId,option}`. This is not free-text answer or raw action dispatch. |
| steer | steer | none | Writable selected chat/thread and queued nonremoved user entry; wire `{botId,taskId?,entryId}`. |
| unqueue | unqueue | none | Same conditions; never pass a threadId as owner Bot. Host command acceptance is not proof of tombstone completion. |

The public app `Conversation.action` selects one of these four; there is no official or bridge generic `action` method. All use the feature worker, request ID, original context, conservative per-Bot lock, 20-second deadline, 64 retained slots, final-boundary recheck and existing error classification. `poll().commands[id].pending === false && kind === 'featureAction'` gives succeeded/failed/notSent/unknown. Evidence is deliberately `accepted` for these commands, so the adapter must not forge an answered card, removed queue entry or finished task from acceptance. The next genuine Host event supplies the changed entry. Pending/Unknown cannot be ACKed; Unknown keeps the resource scope locked. A verified non-Unknown terminal result is released with `ackCommand`. Target includes entryId/seq/expectedRev and taskId where applicable; late results keep original generation/context.

## Library write

`api` additionally accepts `renameArtifact {botId,artifactId,title}` with UUID artifactId and a trimmed nonempty title of at most 200 UTF-8 bytes, without control characters. This is the official Library HTML-artifact rename, not Agent file rename, upload rename, filesystem rename, or version restore. Native checks owner, validates returned artifact id/Bot/title and projects only public metadata. A matching result yields canonical evidence; missing/mismatched result is Unknown. Other unsupported Library write names are explicitly rejected. All earlier Library reads/hash/version/identity rules remain unchanged.

## Status

Implemented in production native dispatch: permissions/revision projection, beginUpload/uploadChunk/dropUpload, staged-file or text+file send, main-chat quote/quotePart, permission/decision/steer/unqueue tracked actions and renameArtifact. Existing feature method matrix, including real routineSchedule, stays in force.

Not implemented here: RemoteClient scope/revision/durable receipt ledger, account/SSH/Cloud adapter, saved-file output, thread quotes/calls, arbitrary raw Host API or IO. No Host/ACP/model/native UI/picker/clipboard/SSH/account operation was executed to validate this increment. Loopback checks do not establish TSX adapter integration, real File/QuickJS Promise/GC execution or screenshot/visual correctness.

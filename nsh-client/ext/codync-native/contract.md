# codync-native Session v1

This is a native backend, with no Rust components or UI registration. `Bridge.version()` and `Bridge.digest(text)` remain synchronous. NSH v0.8.0 commit `9a8afffa70042b74600217e0862ae7e364635e61` documents `#[class]`, `Instance<Self>`, `Later<T>` and `blocking` in `docs/dev/rust-classes.md`; `JsonValue` is serde_json::Value. The bridge uses those actual types.

The implemented feature extension in `feature-contract.md` adds exact global/Bot read and tracked mutation allowlists, plus one bounded action worker. Its per-method scope and lifecycle rules supersede the initial Bot-only read list and two-worker description below. The initial chat/Memory/Library channels and their existing limits remain in place.

The generated TypeScript JSON types are `unknown`: `poll(): unknown`, `command(name: string, payload: unknown): unknown`, and `read(method: string, body: unknown): Promise<unknown>`. The JSON structures below define the decoding contract. The constructor, `close(): void`, and NSH-generated `dispose(): void`/`[Symbol.dispose](): void` are verified by the extension declarations test, with the official test-only `declarations` feature enabled.

```ts
import { Session } from 'codync-native';
const session = new Session(); // no Host, credential, or Keychain access
session.command('connect', {}); // explicitly start the existing local Runtime, off the engine thread
const state = session.poll();
await session.read('memory', { generation: state.generation, botId: '...' });
session.close();
session.dispose(); // NSH-generated; also closes on GC
```

## Lifecycle and limits

- Constructor only starts two bounded local worker loops. No network or credential access until explicit connect. No options accept URLs, tokens, arbitrary paths, or Host method names.
- `command(name: string, payload: JsonValue): JsonValue` is synchronous admission, never Host success. Returns `{ok:true,requestId:string}` or `{ok:false,error:{code,message}}`. The command result appears in poll until `ackCommand`.
- `read(method: string, body: JsonValue): Promise<JsonValue>` reserves a slot synchronously using the documented `Result<Later<JsonValue>, String>` signature. NSH converts it to a Promise. Invalid arguments, capacity, closed and stale selection reject; Host errors return `{ok:false,requestId,sessionId,method,generation,botId,context,request,error}`. Success returns the same identity envelope with `{ok:true,value}`. `context` captures `online`, `historyGeneration`, `selectedBot`, `selectedThread`; `request` echoes the validated original body, including file/version identity, on both success and failure. TS must additionally bind its panel's current target/request to that identity when switching files inside one Bot. No cache fallback and no automatic retry. Runtime identity is checked before/after I/O and again when the reply is consumed.
- 64 command admissions/results; 8 read slots, including queued, running and unconsumed results. One fixed read worker and one command/projection worker per Session, no thread per click. Input 64 KiB; poll at most 2 MiB; read HTTP response at most 16 MiB (file chunks retain the stricter existing shared-file limit).
- `close(): void` immediately rejects new bridge work and marks poll closed; worker cleanup and Runtime disposal run off the engine thread. Close is idempotent. On observing shutdown, the Runtime command worker skips queued mutations, records NotSent for queued sends/tracked APIs/reactions, and preserves Unknown. Work already executing may finish within its existing timeout (SSE has a 45-second transport timeout; thread creation also has a bounded sync stage); close does not claim immediate transport cancellation. No new bridge requests or automatic reconnect start after close. Async replies from a closed Session fail closed. The closed poll is a retained presentation, not proof that an outstanding mutation completed; send terminal records are persisted, while API/reaction results are session-local. A close response is never a successful send receipt.

## Poll

`poll(): JsonValue` returns a bounded cached projection. It does no filesystem/network work. Fields: `contract:1`, `sessionId`, `closed`, `connected`, `generation` (bridge selection epoch string), `selecting`, `snapshot` and `commands` (bridge command result map, IDs as strings). If the cache mutex is busy, poll returns only `{contract,sessionId,busy:true,closed,generation}`; retain the previous presentation and do not treat this as an empty snapshot or completed selection.

Each command slot retains `command`, captured `generation`, `botId` (null for unscoped actions), `context` (null where unscoped) and `pending`. Completion adds `ok` and either `kind/runtimeId` or `error`. Results are scoped by the outer `sessionId` plus their map key; a late result must never be attached to whatever Bot happens to be selected now. `ackCommand` completes synchronously by removing an already completed slot and creates no new slot.

Snapshot fields: `online`, `hostStatus`, `hostVersion`, `computer` (`null` or `{id,name}` for the current local Host), `revision`, `selectedBot`, `selectedThread` (`botId/taskId/threadId` or null), `historyGeneration` (Runtime generation string), `responseState`, `responseBotId`, `responseAfterSeq`, `notice`, `bots`, `messages`, `threadMessages`, `traceMessages`, `threadTitle`, `threadStatus`, `history`, `sendReceipts`, `apiReceipts`, `apiPending`, `reactions`, `reactionObservations`, `libraryUpdates`, `truncated`. `computer` is session-scoped metadata, not selected-Bot state; its fallback, event, identity, quota and close semantics are frozen in [`session-computer-name-contract.md`](session-computer-name-contract.md). Main-chat history also exposes a `history.window` identity/cursor and bounded `history.updates` SSE journal; see `feature-contract.md` for their exact semantics.

Arrays of bots/messages have explicit limits and overflow indicators. Each projected `snapshot.bots[]` roster row has a read-only top-level `lead:boolean|null` marker copied only from the official Host BotConfig `lead` boolean. Missing or malformed source values project as `null`; a size-truncated fallback row may omit it. Consumers must treat anything except explicit `false` as protected/unknown and must not offer Hide. The marker is not included in writable `config`; `updateBot` cannot set `lead`, and the Host rejects a Bot update that would leave a lead hidden. Hidden Bot rows remain available to the UI's restore list. A row too large for the projection becomes an identity-preserving stub with `truncated:true`, never an invented successful read. Raw page cache, remote account/capability state, tokens and routine webhook credentials are not exported. Every retained send receipt, including Unknown, remains in the projection. Oversized presentation data is omitted before receipts; receipt overflow fails the projection explicitly instead of silently deleting Unknown outcomes.

`generation` changes immediately when select/loadThread/startThread is admitted; replies carry the captured epoch and Runtime Bot/thread/history identity. TS must discard results when their identity differs from current poll. Bridge repeats that check before and after I/O. Generations are not Host parameters.

Scoped commands capture the cached Runtime selection at admission and compare it again before dispatch; they cannot silently retarget to a newer thread. `selecting:true` blocks scoped reads/actions until the target has loaded. If a selection cannot be confirmed within its bounded observation window (25 seconds, 40 for creation), it remains blocked until an explicit select/loadThread rather than inferring readiness. The previous presentation can still be displayed.

## Commands (exact keys; unknown keys rejected)

| name | payload | result/meaning |
| --- | --- | --- |
| connect | `{}` | start local Runtime once; completion means Runtime constructed, not authenticated |
| refresh | `{}` | enqueue existing refresh; online comes from snapshot |
| select | `{botId}` | select an existing roster Bot; increments bridge generation |
| loadThread | `{botId,taskId,threadId}` | validated task/thread association; increments bridge generation; an already loaded current thread returns `kind:'alreadySelected'` without a refresh |
| loadOlder | `{botId,generation}` | existing generation-aware main history request |
| send | `{botId,generation,text}` | captured current main/thread destination; returns `runtimeId` for send receipt; no local path/uploads in v1 |
| stop | `{botId,generation}` | exact current destination; tracked official stop; returns `runtimeId` for API receipt |
| startThread | `{botId,generation,text}` | tracked official startThread; returns API receipt ID; increments bridge generation |
| reaction / readReaction | `{botId,generation,entryId,seq,emoji?}` | dedicated existing reaction channel; emoji only on reaction; returns reaction `runtimeId` |
| ackSend / ackApi / ackReaction | `{id}` | acknowledge a terminal receipt; Sending/Unknown cannot be discarded by ack |
| confirmUnknownSend | `{botId,generation,entryId,id}` | explicit exact loaded user-entry/nonce confirmation through existing Runtime; persists Sent only if matched; never resends |
| ackCommand | `{id}` | release one completed bridge command result; cannot delete pending results |

All scoped actions are checked against current selection, online/roster state and supported Runtime semantics. No generic api_action, arbitrary method, global permission/model changes, window/menu/clipboard/picker bridge or Rust component export exists.

Mutation outcome is read only from its Runtime receipt: `Sending`, `Sent`, `NotSent`, `Rejected`, `Unknown` for sends and `Succeeded`, `Rejected`, `NotSent`, `Unknown` for API/reaction. Admission and empty HTTP bodies never imply send success. `ackSend` refuses Sending/Unknown; `ackApi`/`ackReaction` refuse pending/Unknown. No automatic replay or fresh-read-as-success inference.

## Reads, Memory and Library

Every read requires `{botId,generation}` matching the selected owner Bot and local epoch. Only these methods are accepted:

- `memory`: optional `minimumMemoryRev` (decimal string); wire is exact official `{botId}`. Reply must have a `memoryRev` at least that floor and retains facts and file listing. Bridge stores no page success cache. A group Bot is refused by Host.
- `memoryFile`: also `{shared:boolean,file:string}`, optionally both `{listedVersion:number,listedHash:string}` from the Memory listing. File is a validated relative single filename, not an arbitrary path. Wire fields are exactly `{botId,shared,file}`. Returned path is display-only, never local read authorization. Checks file/layer, content SHA-256, at most 20 unique version identities and their owner/name; supplied listing guards must match the current content and version. No historical-version read or write method. TS must invalidate a selected file when its current Memory list/revision changes.
- `library`: exact official `{botId}`. Returns Host `{items}` without combining Bots. `libraryUpdates` is invalidation information, not a canonical list or success receipt.
- `readFile`: also `{entryId,fileId,offset}`. Resolves the existing shared-file Target from the current loaded main/thread entry, or for an unloaded main-chat FileRow authorizes one exact `kind:'file'` row from the current Bot's canonical Library at offset zero. It validates owner/version/size and uses the existing dedicated shared-file worker. Wire is exactly `{entryId,fileId,offset}`. Agent fileId is never uploadId. Library-only targets use a bounded 16-entry, 60-second authorization cache fenced by Bot, Runtime history generation and `libraryUpdates`; thread files still require a loaded selected-thread entry. See [`library-file-read-contract.md`](library-file-read-contract.md).
- `readArtifact`: also `{artifact}` where artifact is the exact current Library metadata (`id`, `botId`, `entryId?`, `title`, `size`, `sha256`, `createdAt`, `updatedAt`, `rev?`). Requires unchanged main-chat context. Reads the canonical Library first and after downloading; exact owner/version must remain present once. Wire is `{botId,artifactId,offset}`, in 384 KiB chunks, total at most 5 MiB; verifies the whole SHA-256. Reply value is `{data:base64,size,integrity:'sha256',target:requestBody}`. Content is inert bytes; never executed or opened.
- `readUpload`: also `{entryId,uploadId,name,size}`. Requires the exact attachment in current main-chat Library before/after downloading; wire is `{botId,uploadId,offset}`. At most 20 MiB, 384 KiB chunks. Reply uses `integrity:'size-and-chunks-no-server-hash'`; the official protocol has no content hash. Agent files cannot use this method. Thread uploads with `taskId` are unsupported in v1.
- `threadHistory`: exact selected `{botId,taskId,threadId,cursor,limit}` page; see the selected-thread transcript contract in `feature-contract.md`. It reads through the official Host `history` storage cursor using only the validated thread's own ID, not the owner Bot's main chat, and never mutates Runtime or merges a page implicitly.
- `mainHistory`: exact selected main-chat `{botId,cursor:{botId,historyGeneration,beforeSeq},limit:1..100}` page; see the selected Bot main-chat contract in `feature-contract.md`. It returns ordered older rows and known removal IDs through the official `history` method for the selected owner. It neither merges into Runtime nor treats `loadOlder` admission as a page result; TSX retains earlier pages separately from the 200-row poll projection.

`readFile` returns one verified-size chunk with `value.target:{entryId,fileId,name,size,sha256,offset}` and `integrity:'chunk-only-verify-whole-file-sha256'`. Callers must compare this target on every chunk and verify the complete file's SHA-256 before using it; chunk success does not claim whole-file integrity. File size at most 20 MiB. All other read method names are rejected. Memory returns current content/hash and version listings, not historical content or a listed-version guarantee. Memory edit/delete/history rollback and Library rename/delete are not supplied. Artifact save/open and the separate exact Bot-file `Session.saveBotFile` are native OS capabilities documented in their respective contracts; they do not add general file access.

## Integration

Owned changes are restricted to `nshm/**` and `nsh-client/ext/codync-native/**`. Root workspace already contains nshm plus the extension and excludes old Rust UI; no root/nsh.json change is required by this contract. The Runtime source reuse is frozen from the reviewed message-files-joint tree, including send receipt persistence/Unknown, pagination generations, SSE/tombstones, reaction and bounded shared-file worker. Subsequent integration must apply exact hunks and retain other teams' independent fields.

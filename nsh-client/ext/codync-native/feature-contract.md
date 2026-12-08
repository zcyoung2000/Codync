# Feature bridge extension, version 1

This extends `contract.md`; it does not replace the existing chat/Memory/Library channels. Product source ownership remains `nshm/**` and `ext/codync-native/**`. No Host or Cloud route is supplied by TypeScript.

## Adapter seam

Native `read(method, body)` accepts the exact method fields below plus `generation: string`. Bot methods additionally require the actual selected `botId`; global methods must not be given an injected Bot. Every response retains `sessionId`, `generation`, `requestId`, `method`, `request`, `context` and `ok/value` or `error`. Global calls are permitted with no selected Bot, but require the authenticated local Runtime to be online. A selection epoch change invalidates a global result as well. The store must bind the original session/epoch and exact method/request, rather than attach a response to the current panel.

`command('api', {generation, method, body, label})` admits only the declared mutations. It returns `{ok:true,requestId}`; this is admission only. `poll().commands[requestId]` stays `pending:true` until the fixed native action worker completes. The terminal entry has `ok:true, kind:'featureAction', outcome:'succeeded'|'failed'|'notSent'|'unknown', message, value?, evidence?, scope, method, generation, context`. `ok` means the bridge produced a receipt, not that the operation succeeded. Map its `outcome` to `FeatureClient.mutate`. Never map the initial admission or Runtime enqueue to `succeeded`.

One action worker per Session, bounded shared command/result capacity 64, no retry. Inputs are at most 64 KiB and action HTTP responses at most 4 MiB. Most queued operations have a 20-second deadline including preflight reads; `updateConnector` has a 100-second deadline because the official connector readiness check can take 90 seconds. Reads reuse the existing 16 MiB HTTP input ceiling and additionally reject public projections over 4 MiB. Mutation outcomes are retained until `ackCommand {id}`; pending and Unknown cannot be acknowledged or evicted. A pending/Unknown action blocks another mutation in the same resource scope. Selection-bound jobs are checked immediately before dispatch; a changed selection before dispatch is `notSent`. A changed selection after dispatch keeps the original receipt identity and actual outcome. It never targets the new Bot. Close refuses new work, records queued API work as `notSent`, and permits only the bounded already-dispatched call to settle. Session-local receipts are not a durable account/Remote ledger.

Evidence describes only this request: `canonical` is a checked object-bearing Host result, `accepted` is a Host acknowledgement of a request whose later execution is asynchronous. A successful start/run/stop acknowledgement does not prove an agent has finished, a stopped process has exited, or a workflow has completed. Ordinary projection/refresh success cannot settle Unknown. HTTP 4xx is a verified refusal; loss of transport, oversized/malformed success, mismatched canonical identity and 5xx are Unknown after dispatch. Workflow HTTP-200 `{ok:false,conflict:true}` is `failed` with its conflict value retained, not a successful save.

## Read matrix

| Method | Exact official body (apart from generation) | Scope / constraints |
| --- | --- | --- |
| hello | `{}` | global; public capability/backends subset, no keys, cloud URLs or raw Host payload |
| connectors / skills / credentialLogins | `{}` | global; official public metadata only. Credential/connector dispatch may unlock the Host vault; no password/env/header values are returned |
| agentModels | `{backend,loginProfile?:string|null,refresh?:false}` | global agent/login identity; no forced model refresh |
| usage | `{refresh?:boolean}` | global usage projection. `refresh:true` can query subscription services/update the Host usage cache, but does not change shown/order configuration; bounded timeout may reject a slow refresh |
| networkView | `{}` | global; refreshes peer directory asynchronously upstream, never creates/joins/leaves a network |
| marketConnectors | `{search?:string,cursor?:string}` | global; network-backed public catalogue |
| marketSkills | `{}` | global; network-backed public catalogue |
| skillDetails | exactly one of `{id}` / `{source}` | global; installed skill ID or official catalogue source, not a filesystem path |
| routines | `{botId}` | selected owner Bot; public listing, no webhook credentials |
| routineSchedule | `{draft}` or `{triggers,timeZone?}` | global pure schedule preview through the real official Host dispatch (not an invented API); nested schedule/trigger schema is validated |
| workflows | `{}` | global; official `hello.workflows` capability required |
| workflow / workflowVersions | `{id,reveal?:false}` / `{id}` | workflow object identity; reveal secrets forbidden |
| workflowVersion | `{id,versionId}` | exact workflow/version; Host verifies association |
| workflowRuns | `{id,limit?:1..100,before?:{startedAt,id}}` | workflow/cursor identity |
| workflowRun | `{runId}` | run identity checked in response |
| olderThreads | `{botId?,before?:integer}` | selected owner when botId supplied; global archive otherwise; no synthetic Bot selection |
| threadHistory | `{botId,taskId,threadId,cursor,limit:1..100}` | selected exact owner/task/thread; cursor is bound to that target and Runtime history generation |

`agentAuth` is deliberately not a read. Official `api/mod.rs` unlocks the vault and `api/host.rs` can call `agent_signed_in`, answering pending chats. Pages must use the tracked action seam, with explicit user activation. No arbitrary `api_read`, Host path, headers or token is exposed.

### Selected thread transcript pages

The initial `loadThread` remains the existing `threadEntries` Host request `{botId:<owner Bot>,threadId}` and returns at most the newest 500 transcript entries. `loadOlder` is only for the selected Bot's main-chat history; it never loads work-thread history.

`read('threadHistory', body)` is the only older-page seam. Its exact body is `{generation,botId,taskId,threadId,cursor,limit}` where `cursor` is exactly `{botId,taskId,threadId,historyGeneration,beforeSeq}`. `historyGeneration` and `beforeSeq` are decimal strings; `beforeSeq` is positive. `limit` is an integer from 1 through 100. The cursor target must equal the request target, the cursor history generation must equal the current Runtime history generation, and the current selected thread and its work-row association must still equal all three target IDs before and after the Host read. The outer bridge generation and Session ID are also retained by the normal `read()` envelope.

For this typed adapter only, the native worker uses the official `history` route with wire body `{botId:<threadId>,beforeSeq:<cursor.beforeSeq>,limit}`. This is the thread's own Host chat key, not its owner Bot ID: official Host work threads have their own bot row/transcript, and `threadEntries` itself reads `store.history(threadId, i64::MAX, 500)`. The route returns entries oldest-first for the requested sequence boundary. The adapter does not accept a caller-selected Host route or a generic history query.

The value is `{target:{botId,taskId,threadId},entries:[...],nextCursor:null|{botId,taskId,threadId,historyGeneration,beforeSeq},exhausted:boolean}`. A full page returns a cursor bound to the first raw entry's sequence and `exhausted:false`; a short or empty page returns `nextCursor:null` and `exhausted:true`. The page validates every raw entry's thread-key `botId`, nonempty unique ID, strictly ascending positive sequence below the supplied cursor, and count at most `limit`. The existing chat-entry projection is reused; at most 100 raw entries are read, each projected row is capped at 16 KiB, and the public page is capped at 4 MiB. Tool/non-chat rows may be omitted from `entries`, but still advance the raw page cursor.

The client starts with a cursor bound to the oldest currently exposed `threadMessages` row and the same owner/task/thread/history generation. It prepends older entries by ID, sorts by sequence, and keeps the current poll's live copy on duplicate IDs. A stale selection/cursor, malformed Host page, Host error, or transport failure returns the normal failed read envelope; it never returns an empty successful page or changes Runtime history. Reads have no mutation receipt/Unknown state, are not automatically retried, and must leave existing client messages visible on error. A full page may be followed by one empty terminal page when the transcript length is an exact multiple of the requested limit.

## Mutation matrix

| Method family | Exact official fields | Scope / evidence |
| --- | --- | --- |
| createBot | supported public editable config, required name/backend for agents or kind/members for groups | global roster; returned bot ID is canonical; first creation needs no selected Bot |
| updateBot | `id` plus supported public editable fields | selected Bot ID; canonical returned bot ID must match |
| deleteBot | `{botId}` | selected Bot; accepted acknowledgement |
| stop | `{botId}` | selected main Bot only in this seam; thread stop uses existing chat command |
| renameWork / dropWork | `{botId,taskId,title}` / `{botId,taskId}` | selected owner and actual task; accepted acknowledgement |
| saveRoutine | `{botId,id?,name,instruction,triggers,enabled?,timeoutSeconds?,folder?}` | selected owner + Routine; canonical routine ID/owner checked; no key rotation |
| setRoutineEnabled / deleteRoutine / runRoutine / cancelFollowUp | `{botId,id,enabled}` / `{botId,id}` | selected owner + Routine/follow-up; runs are accepted, not finished |
| createWorkflow | `{title,graph?,script?,triggers?}` | global workflow list; canonical new ID |
| renameWorkflow / deleteWorkflow / setWorkflowEnabled | `{id,title}` / `{id}` / `{id,enabled}` | exact workflow; returned summary ID checked where present |
| saveWorkflowGraph / saveWorkflowScript | `{id,baseRevision,graph}` / `{id,baseRevision,script?,triggers?}` | workflow/revision; conflicts retained as failure |
| restoreWorkflowVersion | `{id,versionId}` | Workflow-only restore, never Library restore |
| startWorkflowRun | `{id,requestId,fromNodeId?,input?}` | workflow/request identity; accepted run acknowledgement |
| runWorkflowStep | `{id,nodeId,requestId}` | workflow/node/request; accepted |
| stopWorkflowRun | `{runId}` | actual run; accepted |
| retryWorkflowStep / decideWorkflowStep | `{stepId}` / `{stepId,approved}` | actual step; accepted; no invented workflowId Host parameter |
| setUsageShown / setUsageOrder | `{id,shown}` / `{ids}` | global usage configuration; canonical usage projection |
| networkCreate / networkJoin | `{network?,name?,connector?,invite?}` | global networking; invite required only for join; exact original action receipt |
| networkInvite / networkLeave | `{network: nonempty string}` | explicit exact network required; null/default target refused; temporary invitation only in this action result |
| credentialRemoveLogin | `{id}` | global credentials, ID only; no password return |
| installConnector | registry `{registryName,option,inputs}` or custom `{name,command?,url?,env?,headers?}` | global extensions; exact variants, no generic route. Secret inputs are write-only and never in receipts |
| updateConnector | `{id,name?,description?,command?,args?,env?,url?,headers?}` | exact existing connector ID. Local `command/args/env` and remote `url/headers` fields cannot mix; `env`/`headers` values are write-only string/null patches. Registry items remain refused by the official Host. Returned `connector` is public metadata only. |
| importConnectors / removeConnector | `{config}` / `{id}` | global extensions; JSON MCP configuration is a bounded explicit installation action |
| installSkill / removeSkill | `{source}` or `{name,description,instructions}` / `{id}` | global extensions; install source must be supported by the official implementation |
| agentAuth | `{backend,loginProfile?}` | global agent/login, explicit tracked action; may resume pending replies upstream |

All fields/types and nested budgets are checked by `bridge/features/schema.rs`. Unsupported config fields are rejected rather than silently dropped. A product label is display-only, bounded, and never selects a route. Workflow graph fields are bounded data as the official `Graph.nodes[].fields` schema defines, not API passthrough. Capability checks use the actual Host `hello.workflows` flag; local authentication and upstream `devices::permit` still apply. Scope keys, session/epoch and request IDs are adapter metadata, never extra Host parameters. `startWork` is not an official Host method and is explicitly refused; no substitute task mutation is inferred.

### Connector edit and OAuth lifecycle

`updateConnector` uses the tracked `command('api', {generation,method,body,label})` path. Its receipt retains the exact connector ID; it shares the conservative global `extensions` resource lock with connector installation/removal and OAuth. The only Host body fields are `id`, optional `name`, `description`, `command`, `args`, `env`, `url`, and `headers`. Local and remote field families cannot be mixed. `args:null` preserves existing arguments and `args:[]` clears them. `env` and `headers` are string/null patch maps: null removes a key, string replaces it. Their values are never returned by `connectors`, the canonical receipt, or `poll()`. A changed URL requires replacement `headers` under the official Host contract; an OAuth connector refuses manual Authorization changes. Host validation remains authoritative for existing source kind, registry ownership, credentials and concurrent revisions. Remote updates are saved before readiness verification: HTTP 400/409 after dispatch is conservatively `unknown`; 401/403 are `failed`. No automatic retry or read-based unlocking is provided. The 100-second queued-operation deadline covers the official 90-second readiness check. A successful canonical result is `{connector:<public connector>,verify:null|{status:'ready',toolCount?}}`.

OAuth is outside generic `command('api')`. The dedicated `Session.connectorOauth('connectorSignIn', {generation,id,showsCode:true})` uses the same bounded action worker and returns a one-shot promise result. It is global, requiring an online explicitly connected local Host and the current Session generation, but no selected Bot. Only a validated `{url,callback:'host',code?}` start result is delivered, with `evidence.kind:'accepted'`: it confirms flow initiation, not completed sign-in. The TSX caller may offer the returned URL/device code once and explicitly read `connectors` to observe actual public auth state. The authorize URL/state and device code never enter retained poll receipts. Local OAuth completes at the official Host `/oauth/callback`; GitHub device-code polling also belongs to the Host. App-supplied `connectorSignInFinish`, state/code callbacks and `callback:'app'` are refused; no Remote account flow is activated. Poll retains only identity/status metadata and marks `pending:true,awaitingConsumer:true` until the one-shot consumer settles, so premature ACK is refused. ACK a consumed known terminal result with `ackCommand {id:requestId}`. Dropping a successful consumer, closing or changing its Session/selection discards sensitive data and keeps Unknown unacknowledgeable; a known `notSent`/`failed` remains that known outcome. No browser is opened by native code and no Unknown action is retried or unlocked by a later read.

Routine Webhook credentials use a separate `Session.routineWebhook({generation,botId,id,rotate})` promise, not feature `read()` or generic action receipts. First await `Session.read('routines', {generation,botId})`: a successful, still-current projection now populates the Runtime's existing eligibility cache without webhook keys. Access requires the online selected Bot's main chat and a saved Routine with an actual webhook/event trigger. A Routine draft or unsaved trigger is insufficient. The Host wire body is exactly `{botId,id,rotate}`; Session generation and Runtime history selection generation remain separate. The result envelope is `{sessionId,requestId,generation,selectionGeneration,botId,routineId,rotate,outcome,value?|error?}`; IDs/generations are decimal strings. A successful `value` contains official `{url,localUrl,key,needsAccount,connected}` and never enters `poll()`; there is no generic command ACK for this channel. The existing Runtime webhook executor and four-slot budget are reused, with a 60-second HTTP timeout and a 65-second bounded consumer wait. The existing guard fences transport-Unknown rotation until a fresh `rotate:false` credential read; consumer loss/staleness is not a generic reconciliation protocol. A stale/closed consumer discards the key, reports Unknown for succeeded/unknown dispatch, and preserves known `notSent`/`failed` outcomes. TSX must keep its unresolved target blocked and never infer permission to replay. Neither seam generates routine triggers or opens URLs.

## Separate capabilities and current gaps

Remote `scope/revision`, durable old-scope receipts, account/SSH/Cloud wrappers and final fingerprint/preview checks are not provided by this extension. The Remote TSX contract is valid as an adapter requirement, but a generic Host API worker cannot safely implement it. Return explicit unsupported/notSent at the application adapter; do not route it through selected Bot, invent an initialized account scope or claim an account operation succeeded.

Official NSH v0.8.0 `docs/dev/rust-classes.md` supports `Vec<u8>` as `Uint8Array`; `nsh-js/src/web/blob.rs` implements `File` through Blob `slice` and `arrayBuffer`. The existing path-based Runtime upload worker is not a File capability. A future byte uploader must use chunks at most 384 KiB, total at most 20 MiB, exact Bot/task/epoch and upload identity, a fixed worker, sequential offsets, final official `attachment` proof and no arbitrary path. This expansion does not yet export that uploader: `stageUpload` and `saveAttachment` must remain explicitly unsupported, not fake successful paths. No system picker/clipboard/save or Remote action was executed.

## Adapter changes required in the integration tree

Classify global versus Bot reads before adding the envelope. For `mutate`, await terminal `commands[requestId]`, check captured session/epoch/method/scope, map `outcome`, and ACK only a non-Unknown terminal result after the consumer records it. Preserve conflict value and evidence. `agentAuth` must use explicit `mutate`, never `read`. UI action labels should say requested/accepted when evidence is accepted. The integration tree's latest `app/protocol.ts`, `app/store.ts` and Extensions page now contain those corresponding adaptations; their validation belongs to the integrator. No TSX shared/store file is changed in this native-owned patch.

## Public Bot configuration

The public projection retains the BotEditor editable fields listed in `BOT_FIELDS`, plus explicit presentation flags. It never returns a raw config object, environment variables, token, arbitrary extra properties or routine webhook keys. `id` remains the outer roster row identity, not a caller-editable config field.

| Field | Actual official representation / absence |
| --- | --- |
| backend | string; empty string is valid for a group; no synthetic backend default |
| cwd | string, including the empty group/managed-workspace presentation; null is rejected for mutation |
| kind / members | `agent` or `group`, and string IDs; missing kind is not synthesized by this projection |
| harnessMemory | bool when switchable, explicit null when there is no switch; null round-trips as the official `null_as_false` mutation input |
| harnessMemoryShared | computed bool/null preserved only when present; read-only, never accepted as an editable field |
| sharedMemory | bool/null preserved without replacing absence by false; upstream sync normally resolves it to a bool |
| managedWorkspace / plain | public boolean flags, only when present; neither authorizes local file access |
| memoryRev / rev | nonnegative integer only when present; history generation and bridge epoch remain separate decimal strings |

`work` retains its existing bounded task projection. `engine` and `permissionMode` retain the existing string/null presentation aliases; official Bot mutations use `backend`, `permission` and `mode`. Input config validation is separate from runtime scope/roster checks and upstream authorization.

## Selected-thread model extension (static implementation; not runtime-accepted)

`command('api', {generation,method:'setThreadModel',body:{botId,taskId,model:{id,options}},label})` uses the existing bounded feature worker, result slots, original-context receipt and per-Bot pending/Unknown lock. No new Runtime/Snapshot fields, raw route, worker or Remote activation are added. `generation` remains the bridge decimal-string epoch; Bot/task/thread identity comes from the currently selected loaded thread and its official work row, not from a model catalog or the current UI panel at completion.

This stage deliberately supports model/settings changes only for that selected existing thread. `model.id` is required and is null for the agent default or a string of at most 200 UTF-8 bytes; `options` is a required map of at most 100 string entries. Keys are nonempty and keys/values are at most 200 UTF-8 bytes, with no control characters. Extra model/body keys, `backend` and `loginProfile` are rejected. Switching agents/logins, waiting tasks, main-chat model changes via this method and unselected/archive-only tasks are unsupported here. This is narrower than official Host `setThreadModel`; it does not claim all thread-model/agent capability from `hello.threadAgent`.

Native verifies online, the captured Session/selection/history epoch, the selected owner Bot, exact selected task/thread association, `talk:true`, no foreign source, and a valid explicit official work-row model. Missing model (including fallback-agent rows), permissions or association fails closed. It reads official `hello` on the feature worker and requires `threadModel:true`, then rechecks the target after preflight and at the final HTTP-send boundary. Failure before mutation dispatch is notSent. The work projection now retains only a valid model and bounded official `agent`, `runsOn` and `loginProfile` strings when present; absence is not synthesized into a model/agent/default login or edit permission.

Admission is not success. A valid official response must contain exactly boolean `agentChanged:false` and `loginChanged:false`; missing/malformed/true flags or extra fields are Unknown because this request did not ask to switch agent/login. Only these two public flags are retained as `value`, with evidence `accepted`, never a fabricated canonical work row. `target.model` records the requested model with the original Bot/task context; it is correlation metadata, not proof of a later model/agent projection. Success means this exact request received the synchronous official result; the agent may reconfigure only after its current turn. No optimistic Runtime state rewrite, automatic replay or refresh-as-success recovery occurs. Actual Host events must update the displayed work row. A changed selection after dispatch leaves the receipt attached to its original context; Unknown cannot be ACKed and continues to lock the Bot scope. Known terminal receipts use the existing `ackCommand` lifecycle.

The official operation has no expected-revision/CAS argument. This stage does not invent one, claim protection from an independently concurrent external writer, or infer success from a fresh catalog/row. New regression source covers schema budgets, projection, final-boundary association/permission checks, capability refusal, late replies and Unknown retention; execution count is zero under the inherited test/unified-check breaker. Remote remains disabled, and no model/Host call was made while implementing this extension.

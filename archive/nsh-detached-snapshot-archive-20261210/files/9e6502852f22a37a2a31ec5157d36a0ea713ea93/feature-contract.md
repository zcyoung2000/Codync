# Feature bridge extension, version 1

This extends `contract.md`; it does not replace the existing chat/Memory/Library channels. Product source ownership remains `nshm/**` and `ext/codync-native/**`. No Host or Cloud route is supplied by TypeScript.

## Adapter seam

Native `read(method, body)` accepts the exact method fields below plus `generation: string`. Bot methods additionally require the actual selected `botId`; global methods must not be given an injected Bot. Every response retains `sessionId`, `generation`, `requestId`, `method`, `request`, `context` and `ok/value` or `error`. Global calls are permitted with no selected Bot, but require the authenticated local Runtime to be online. A selection epoch change invalidates a global result as well. The store must bind the original session/epoch and exact method/request, rather than attach a response to the current panel.

`command('api', {generation, method, body, label})` admits only the declared mutations. It returns `{ok:true,requestId}`; this is admission only. `poll().commands[requestId]` stays `pending:true` until the fixed native action worker completes. The terminal entry has `ok:true, kind:'featureAction', outcome:'succeeded'|'failed'|'notSent'|'unknown', message, value?, evidence?, scope, method, generation, context`. `ok` means the bridge produced a receipt, not that the operation succeeded. Map its `outcome` to `FeatureClient.mutate`. Never map the initial admission or Runtime enqueue to `succeeded`.

One action worker per Session, bounded shared command/result capacity 64, no retry. Inputs are at most 64 KiB, HTTP responses at most 4 MiB, a whole operation at most 20 seconds including preflight reads. Mutation outcomes are retained until `ackCommand {id}`; pending and Unknown cannot be acknowledged or evicted. A pending/Unknown action blocks another mutation in the same resource scope. Selection-bound jobs are checked immediately before dispatch; a changed selection before dispatch is `notSent`. A changed selection after dispatch keeps the original receipt identity and actual outcome. It never targets the new Bot. Close refuses new work, records queued API work as `notSent`, and permits only the bounded already-dispatched call to settle. Session-local receipts are not a durable account/Remote ledger.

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

`agentAuth` is deliberately not a read. Official `api/mod.rs` unlocks the vault and `api/host.rs` can call `agent_signed_in`, answering pending chats. Pages must use the tracked action seam, with explicit user activation. No arbitrary `api_read`, Host path, headers or token is exposed.

## Mutation matrix

| Method family | Exact official fields | Scope / evidence |
| --- | --- | --- |
| createBot | supported public editable config, required name/backend for agents or kind/members for groups | global roster; returned bot ID is canonical; first creation needs no selected Bot |
| updateBot | `id` plus supported public editable fields | selected Bot ID; canonical returned bot ID must match |
| deleteBot | `{botId}` | selected Bot; accepted acknowledgement |
| stop | `{botId}` | selected main Bot only in this seam; thread stop uses existing chat command |
| renameWork / dropWork / startWork | `{botId,taskId,title}` / `{botId,taskId}` / `{botId,taskId}` | selected owner and actual task; accepted acknowledgement |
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
| networkInvite / networkLeave | `{network}` | exact network; temporary invitation only in this action result |
| credentialRemoveLogin | `{id}` | global credentials, ID only; no password return |
| installConnector | registry `{registryName,option,inputs}` or custom `{name,command?,url?,env?,headers?}` | global extensions; exact variants, no generic route. Secret inputs are write-only and never in receipts |
| importConnectors / removeConnector | `{config}` / `{id}` | global extensions; JSON MCP configuration is a bounded explicit installation action |
| installSkill / removeSkill | `{source}` or `{name,description,instructions}` / `{id}` | global extensions; install source must be supported by the official implementation |
| agentAuth | `{backend,loginProfile?}` | global agent/login, explicit tracked action; may resume pending replies upstream |

All fields/types and nested budgets are checked by `bridge/features.rs`. Unsupported config fields are rejected rather than silently dropped. A product label is display-only, bounded, and never selects a route. Workflow graph fields are bounded data as the official `Graph.nodes[].fields` schema defines, not API passthrough. Capability checks use the actual Host `hello.workflows` flag; local authentication and upstream `devices::permit` still apply. Scope keys, session/epoch and request IDs are adapter metadata, never extra Host parameters.

## Separate capabilities and current gaps

Remote `scope/revision`, durable old-scope receipts, account/SSH/Cloud wrappers and final fingerprint/preview checks are not provided by this extension. The Remote TSX contract is valid as an adapter requirement, but a generic Host API worker cannot safely implement it. Return explicit unsupported/notSent at the application adapter; do not route it through selected Bot, invent an initialized account scope or claim an account operation succeeded.

Official NSH v0.8.0 `docs/dev/rust-classes.md` supports `Vec<u8>` as `Uint8Array`; `nsh-js/src/web/blob.rs` implements `File` through Blob `slice` and `arrayBuffer`. The existing path-based Runtime upload worker is not a File capability. A future byte uploader must use chunks at most 384 KiB, total at most 20 MiB, exact Bot/task/epoch and upload identity, a fixed worker, sequential offsets, final official `attachment` proof and no arbitrary path. This expansion does not yet export that uploader: `stageUpload` and `saveAttachment` must remain explicitly unsupported, not fake successful paths. No system picker/clipboard/save or Remote action was executed.

## Adapter changes required in the integration tree

Classify global versus Bot reads before adding the envelope; current store unconditionally requires/injects selectedBot and must change. For `mutate`, await terminal `commands[requestId]`, check captured session/epoch/method/scope, map `outcome`, and ACK only a non-Unknown terminal result after the consumer records it. Preserve conflict value and evidence. Extensions currently calls `read('agentAuth')`: change it to explicit `mutate('agentAuth')`. UI action labels should say requested/accepted when evidence is accepted. No TSX shared/store file is changed in this native-owned patch.

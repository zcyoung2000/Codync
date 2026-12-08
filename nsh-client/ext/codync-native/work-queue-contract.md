# Work queue actions: native stage 2026-12-08

This additive Session contract is based on integrated commit `784c84604d990f57a2ebaa5f5835ef21540f95ed`. Its native files match native-owner commit `58bd2c41641d2c92bed394431b54189698b8753e`. It changes no TSX, Runtime command variants, Remote activation or selected-chat stop semantics. Implementation and regression source are delivered; no compile, test, formatter, Host or Remote run has validated this stage.

## Exact adapter call

```ts
session.command('api', {
  generation: capturedPoll.generation,
  method: 'workCutIn',
  body: { botId: ownerId, taskId: waitingTaskId, insteadOf: givingTaskId },
  label: 'Let task cut in',
})
```

`generation` is the Session decimal-string epoch from the same usable poll, not `snapshot.historyGeneration`, a task ID, or an inferred local counter. Retain `sessionId` and the captured runtime context as well. The five methods are bot-scoped for locking and context fencing, but their owner is the explicit roster row's `botId`; it need not equal `snapshot.selectedBot`. An initialized, online Session with no selected chat can dispatch a known roster task. Do not select a Bot or thread just to make one of these calls. Existing reads and other Bot mutations retain their earlier selection requirements.

| Method | Exact body | Native eligibility before dispatch |
| --- | --- | --- |
| `stopWork` | `{botId,taskId}` | one current task in `waiting`, `working` or `needsYou` |
| `workFirst` | `{botId,taskId}` | one current `waiting` task |
| `workStartAnyway` | `{botId,taskId}` | one current `waiting` task |
| `workCutIn` | `{botId,taskId,insteadOf?}` | one current `waiting` task; optional giver must be a different unique same-owner live task, `seat:true`, `origin:'bot'`, without a foreign source |
| `retryWork` | `{botId,taskId}` | one current `failed` or `stopped` task, owned work or `source.kind:'routine'`; another Bot's `request` is refused |

IDs are nonempty strings of at most 512 UTF-8 bytes without control characters. No extra fields, null IDs, thread ID, caller-supplied status/permission, raw endpoint or arbitrary body is admitted. `insteadOf` is permitted only for `workCutIn` and cannot equal `taskId`. The owner must occur exactly once in the current Runtime roster and must not be offline/deleted. The task must occur exactly once in that owner's current `config.work`; a conflicting row `botId` is refused. An archive-only row or stale `page_data.threads` is insufficient proof. No archived-task preflight or bulk operation is added by this stage.

Official Host `stopWork` without `taskId` stops every non-ended task. This row seam deliberately requires the ID, so an omitted or null field cannot become a bulk stop. Official `StopWorkDialog.taskId === null` only closes the dialog; it is not a wire bulk-stop request. `command('stop', ...)` and feature `stop` still mean the selected chat's prior behavior and are not substitutes.

## Original menu rules and public inputs

The native guard enforces owner and task eligibility, leaving the Host's dispatcher authoritative for capacity, usage, follow-up relationships and concurrent changes. It does not copy the Host scheduler. TSX should preserve the original menu conditions and re-read after a confirmation:

- Stop is offered for `working`/`needsYou`; the Host also supports stopping a waiting task.
- First is offered when the task is after the first waiting row in Host order. `workFirst` changes order only; if capacity is free, the Host may dispatch work afterward.
- Start anyway is offered for `waiting` with `wait.kind:'usage'`, on a Bot with the actual `slowNearLimit` capability. The Host accepts a waiting task even if usage changed since the dialog opened; it never forces another task to give way and can leave it first in line.
- Cut in is offered for the first waiting task when all seats are occupied, it is not waiting for `after`/`usage`, and another live task can give way. Preserve `maxThreads`/unlimited semantics from the original. A chosen giver is the Bot's own seated live work, not a user-started thread, routine or another Bot's request. When `insteadOf` is absent, the official Host chooses; do not replace it with the selected chat/task. The Host may merely move the target first, and validates the undisclosed `after` relationship itself.
- Try again is offered for failed/stopped tasks except `source.kind:'request'`. A routine retry creates a new run/task, so the receipt never promises the old task ID became active.

`poll().snapshot.bots[].config.work[]` now also preserves the official `seat:boolean`, `origin:'bot'|'user'`, `startedAt:number|null`, `wait:{kind:'next'|'behind'|'after'|'usage',ahead?:number,agent?:string}` and `source.id:string|null` when present and valid. Unknown/missing values are not synthesized into permissions. Official `source` is omitted for the Bot's own and user-started work; `seat` and `origin` distinguish which own work can give way. Runtime rows in `needsYou` correspond to live work for UI actions. Arbitrary extra wait/source fields are omitted.

`config.workTruncated:boolean` is bridge metadata emitted only when `work` is an array; it marks the existing 200-row work projection limit. Preserve Host order. A whole Bot row may instead be `{id,name,truncated:true}` at the existing 16 KiB budget. Missing/ambiguous/truncated rows do not authorize an action; a truncated work list is not sufficient to calculate First/Cut-in position or total seat usage. This metadata is read-only, rejected by `updateBot`, and never sent to the Host.

## Worker, identity, receipt and uncertainty

The existing fixed per-Session feature worker, 64 command/result slots, 64 KiB input limit, 20-second queued deadline and 4 MiB HTTP-response bound are reused. No per-click thread, extra route, selected-chat serial worker, polling retry or optimistic task rewrite is introduced. Online/Session epoch/selection context/owner/task are checked when work starts and again at the final HTTP-send boundary. Changed context, closed Session, expired job or ineligible task before dispatch yields `notSent`; command admission alone is not a terminal result. Normal queue-capacity/admission errors are `{ok:false,error}` with no action sent.

Admission is `{ok:true,requestId}`. Poll the retained `commands[requestId]` until `pending:false`. The result retains `command:'api'`, original `sessionId`, `requestId`, `generation`, `context`, explicit `botId`, `method`, `scope` and `target`. The scope is the string `JSON.stringify(['bot', botId])`; target is exactly `{botId,taskId}` plus `insteadOf` when supplied. The context contains the captured selected chat and history generation, which can differ from the action target; compare both separately. Do not require `context.selectedBot === target.botId` for these five row actions. A selection change after HTTP dispatch does not retarget or erase the receipt.

Official `api/bots.rs::steer_task` returns exactly `{}` after its blocking steering operation returns. Only that empty object is accepted here as `outcome:'succeeded', value:{}, evidence:{kind:'accepted',method,scope}`. This proves receipt of the steering request, not completed agent work, stopped processes, changed task identity, actual start time or a specific giver having yielded. Extra/malformed success fields are Unknown rather than a forged canonical task. Use observed Host/SSE state for presentation; an ordinary refresh is not evidence to settle an Unknown.

Verified HTTP 4xx refusals keep the existing `failed` classification, except `stopWork`/`workCutIn`/`retryWork` HTTP 400/409 is conservatively `unknown`. In official code, Stop can enqueue `Cmd::Stop` inside `tasks::change` before the final store write; Cut-in's `release` carries messages and clears requests before that write; Retry's `archive::bring_back` and routine `sources::run_again` can change persisted state before a later error. The same HTTP error class also includes ordinary refusals and provides no rollback proof, so those cases remain locked. Transport loss, malformed/oversized success and 5xx remain Unknown after dispatch. No operation is automatically resent, and a missing reply is never fabricated as `notSent`. Native does not claim a server-side expected-revision/CAS guard or immunity to another client racing after the final local check.

All five actions share the existing original-owner Bot scope lock with other Bot feature mutations. Pending/Unknown blocks another action in that scope. Record a known terminal result before `ackCommand({id:requestId})`; Unknown and pending cannot be ACKed. A fresh work row, refresh or new selection does not release Unknown. Receipts remain Session-local and are not a durable restart ledger. Close refuses new commands, lets bounded dispatched work settle with its original identity, and leaves queued work `notSent`.

## Source evidence and verification boundary

Read-only original sources under `official-electron/`:

- `apps/desktop/src/renderer/views/ThreadsPage.tsx:83`, `views/thread-menu.ts:44`, `views/chat/WorkDialogs.tsx:22`: row owner/task actions, menu qualifications and dialogs.
- `apps/desktop/src/renderer/store/bot-store.ts:676`: five exact calls and optional Host bulk stop.
- `apps/desktop/src/shared/work.ts:409` and `:531`: waiting order, seats, retry, usage and cut-in qualifications.
- `host/src/api/bots.rs:49`, `host/src/chat/work/steer.rs:30`: exact method dispatch, fields, blocking worker and empty acknowledgement.
- `host/src/chat/work/steer.rs:68`, `:109`, `:174`, `:309`, `:368`: order, giver, start-anyway, stop and retry semantics.
- `host/src/chat/work/tasks.rs:113`, `:634`, `:723`: public work fields and omitted own source.
- `host/src/chat/work/tasks.rs:459`, `steer.rs:80`, `archive.rs:82`, `sources.rs:382`, `host/src/api/mod.rs:43`: partial action effects and HTTP error classification.
- `host/src/api/devices.rs:119`: authenticated local callers and device Control authorization remain authoritative upstream.

The inherited unified-check and Remote failure limits remain at three; this stage runs none of those targets, no equivalent filtered test, no formatter and no production operation. The previously unsuccessful thread-history `rustfmt --check` also remains unverified. Existing Remote evidence included the `Sha256` digest's unsupported `LowerHex` formatting and a later `WouldBlock` read/fixture-destructor panic; subsequent static changes are not a green runtime result. Static patch/hash/source review establishes delivery integrity only. New regression source covers method/body exactness, roster/task eligibility, independent row targeting, final-boundary context refusal, late receipts, Unknown retention and public projection. It remains unexecuted. Two distinct next validation routes, if separately authorized after the breaker root cause is addressed, are (1) pure admission/receipt/eligibility table tests without constructing a Session, network or Remote, and (2) bounded synthetic HTTP barrier fixtures for dispatch/receipt/lifecycle after resolving the old fixture read/teardown failures. Neither is run or claimed passed here.

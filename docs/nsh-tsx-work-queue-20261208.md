# Work queue TSX adaptation

This stage adapts the owner-supplied queue contract on integration baseline `784c84604d990f57a2ebaa5f5835ef21540f95ed`. The final native increment is not integrated here. No working Host queue feature or current binary compatibility is claimed.

## Source mapping

- Official `apps/desktop/src/shared/work.ts:409` preserves waiting order and counts occupied seats; `:529–551` defines retry, usage waiting and cut-in rules. Raw `maxThreads:null` means unlimited; an absent value uses the official default of three.
- Official `renderer/views/thread-menu.ts:51–58` supplies First, Start anyway, Cut in and Retry. `renderer/views/chat/WorkDialogs.tsx:21–64` confirms Stop and selects the task that gives way. TSX uses its existing Menu, AlertDialog and Dialog components; NSH 0.8 TSX bindings and generated AlertDialog/Menu declarations were read, not regenerated.
- The supplied native contract intentionally tightens the giver to a same-Bot live row with no source, explicit `seat:true`, and `origin:'bot'`. TSX follows that requirement rather than inferring ownership from absent seat/origin fields. Stop accepts waiting/live tasks but always names one nonempty task ID.

## Implemented behavior

`work-queue.ts` reads the latest owner work list, refuses archived-only/missing/duplicate/truncated rows, applies eligibility, captures Session/generation/selection context and rechecks after confirmation. First requires a non-first waiting task. Start anyway requires usage waiting and a boolean slowNearLimit capability. Cut in requires the first waiting task, no after/usage hold, full seats, and an eligible explicit giver. Retry requires failed/stopped and a non-request source. At the existing 200-row projection limit, order-dependent First/Cut in stay conservative until the final native completeness contract is reviewed; missing wait data does not invent an eligible Cut in.

ThreadActions now provides five queue controls, Stop confirmation and a live giver chooser. Actions keep the selected-owner restriction of the existing feature seam. There is no automatic Bot selection, optimistic task-state change, retry or polling for completion. No current-chat stop substitution is used.

`protocol.ts` maps all five methods to `JSON.stringify(['bot',botId])` and retains `insteadOf` in receipt targets. Store uses `command('api',{generation,method,body,label})`, a pre-admission identity fence, and the original generation after admission even if a synchronous poll has changed selection. This capture change is limited to fenced queue submissions; existing selection-command generation behavior stays intact.

Terminal results must match Session/request/generation/context/method/scope/target. Successful empty values require exact accepted evidence and display only that the request was accepted. Late results remain in the original receipt scope and cannot update the new selected context's notice. Unknown, mismatched receipts and ambiguous admission retain the original Bot lock without ACK/replay, including across row remounts. Terminal ACK failures also retain an Unknown lock. Existing Bot-scoped mutations share this lock. Retry HTTP 400/409 classification belongs to the native worker: the supplied contract requires Unknown because bring_back/run_again may already have changed storage; TSX does not translate that Unknown into failure or success.

## Pending dependency and verification

The owner must deliver the five native methods, final-send authorization, exact terminal envelope, conservative retry HTTP classification, and projected wait/seat/origin/startedAt/source.id. The old integrated native schema does not accept these new actions; an explicit admission refusal remains notSent. No active owner implementation or native file was copied or edited.

Nine structural cases are authored in `nsh-client/tests/work-queue/Queue.test.ts`: protocol identity, eligibility, giver constraints, invalid projections, confirmation/dispatch races, late acceptance, Unknown/ambiguous admission, giver mismatch and non-bulk Stop. The manifest has no native dependencies, but these cases were **not run**. All compiler/test/fmt/Host/Remote/screenshot breakers remain in force. Only source inspection and Git whitespace/diff review were performed. No visual or end-to-end acceptance is claimed; Remote remains disabled.

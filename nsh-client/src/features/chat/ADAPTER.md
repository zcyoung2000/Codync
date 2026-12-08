# Core chat TSX seam

This feature owns only `src/features/chat/**` and `tests/chat/**`. It does not import the native module, create a second app store, consume native receipt queues, or change shared UI/configuration. `Conversation` is an application adapter, not a collection of new Host API names.

## Entry and lifetime

```tsx
import { ChatPage } from "./src/features/chat/ChatPage";
import { ChatSession } from "./src/features/chat/session";

const session = new ChatSession();
<ChatPage client={client} conversation={conversation} composerAccessory={accessory} />;
```

The exported `ChatPageProps` requires `client: FeatureClient` and `conversation: Conversation`. `composerAccessory` is optional. Do not create a new `ChatSession` on each Bot/tab/thread switch. Session lifetime currently preserves in-memory drafts and pending/Unknown operations across page remounts; disk persistence and restoration of native durable pending receipts remain the app/store's job, not a new claim of this feature.

`target()` is `{botId, taskId?, threadId?, epoch}`. `botId` is the actual owning Bot; thread identity includes the real task and thread IDs. `epoch` advances on every selection transition, including A → B → A. A draft lane excludes epoch and includes all three identity IDs; asynchronous UI requests include epoch. `EntryTarget.botId` is the message's actual owner, which is the thread ID for a thread entry. Never replace it with the selected Bot ID. `messages`, `bot`, `bots`, `threads`, `history`, `activity`, `sharedFiles`, and the client's accessors must read tracked state; NSH components run once.

`messages()` supplies normalized visible entries, including `seq`, actual `rev` where available, raw `data`, and a reliable local marker. `text` follows the existing entry-message projection; do not synthesize chat messages from tool-only entries or drop `data.files`. The page uses stable owner/id/seq keys, newest revisions, oldest-first order, native virtualized `List alignment="bottom"`, prepend-preserving history paging, and streaming updates without imperative scroll-to-end on every event.

## Explicit target methods

- `send(target,text,files,reply)` returns the final classified receipt for that submission: `sent|notSent|rejected|unknown`, exact target, request ID and actual nonce when present. It must not resolve with an intermediate `sending`, infer Sent from a notice, silently switch the active Bot, or retry transport failures. Unexpected/mismatched receipts remain Unknown. Known nonce and request ID must match subsequent review. Native dispatch classification remains authoritative.
- `createThreadFromEntry` is optional application wiring over the existing official `startThread(botId,text)` command. It is main-chat only, verifies the captured owner/id/seq/rev and visible bounded quote before dispatch, and formats the quote as JSON context inside ordinary task text. This JSON format is an application convention, not official reference metadata: the Host does not establish a source-entry reference binding from it. Official chat quotes instead use `send.replyTo` and stored `replyTo`/`reply_to` entry metadata. Bot interpretation of this task-text convention has not been tested. The UI's message context and terminal thread-creation receipt must not be described as proof of a native reference binding or Bot comprehension.
- `reviewSend(originalTarget,requestId)` only checks that original operation/nonce. It may be called while the same lane is selected under a newer UI epoch; the response retains the original submission target/epoch. It cannot dispatch a new message or rebind an old receipt to a new selection. A confirmed unchanged submitted draft clears; any edit, quote selection/cancel/reselect, file edit, or newer same-text draft prevents clearing. Failure never clears. An exception after dispatch without a usable ID stays visibly Unknown and cannot be retried through this session.
- `stop`, `loadOlder`, `refresh`, `selectThread` take explicit targets and revalidate in the app adapter. They do not derive identity from a later current selection. `history` reports actual loading/loadingOlder/hasOlder/error. `activity` reports actual working/canStop/talk/talkFiles/canQueueActions. Missing legacy talk flags are `null`; only explicit false removes talk/file capability. Queue controls require explicit true support. Host enforcement is still required.
- `action(target,action)` maps actual permission `optionId` to `respondPermission`, actual decision choice to `respondDecision`, and current queued entries to `steer`/`unqueue`. The receipt includes exact target and entry. For thread steering, the existing Host protocol names the owning Bot plus task ID, not a thread pretending to be a Bot. The app adapter must use the actual public Runtime route. Every choice on a card shares one pending/Unknown/accepted guard. Accepted means request received; the card is not relabeled answered until its projection changes. Failed/NotSent leaves the row and allows explicit retry. Unknown remains visible and locked, with no auto retry or page-switch bypass.
- A decision's own words use ordinary `send` only for a current main-chat pending card, no `data.thread`, and `ownWords !== false`. They use separate answer text/version and the same lane send/Unknown guard; they cannot consume the main composer draft or bypass a pending card action. No free-text decision endpoint or invented option is used.
- `react` is a toggle. The page and chips share `ChatSession.canReact/react`, restricted to real user/final-agent entries with an existing online owner. All emoji on one entry serialize. `ReactionResult` must include a request ID and exact entry. Success is confirmed only by a validated `source: canonical` observation with actual nonnegative `rev` and reactions, not HTTP 200 alone. Later canonical data never overwrites a newer projection or a different sequence/owner.
- `readReactions` is an app method, not a new Host endpoint. The existing message-files reference's `nshm/src/reaction_actions.rs::execute` uses real `history` with `{botId:entryOwner,beforeSeq:seq+1,limit:1}`, then checks exact entry ID, owner, seq, rev and type. Adapt that existing protected capability if available. A raw history request must not bypass native identity/worker policy. If unavailable, return explicit NotSent/unsupported; do not fabricate fresh evidence. Only a validated `freshRead` supports the separate user action “按当前状态继续（原操作仍未确认）”; equal reactions do not prove the original toggle succeeded. Switching target, deleting/replacing the entry, or receiving a newer revision invalidates continuation.

## Files and system APIs

`Picker.pickFiles`, `Clipboard.writeText`, native Input paste events, and `fs/promises` run directly in TSX. No picker/clipboard/file-drop/system operations were executed in this task. Picker returns `File`, not a local path. `stageUpload(target,File)` is an explicit custom backend boundary returning a target-scoped upload ID and matching name/size/type. The feature limits each message to eight 20 MiB files, blocks sending during staging, serializes staging per lane, and refuses late uploads after target/draft/capability changes.

`uploads.ts` reads only local exact `file:` URLs actually handed to a paste/drop handler, through NSH's existing user-granted-path semantics. It does not list directories, grant broader roots, write source files, or use arbitrary typed text as a path. The dependency-injected reader tests do not access real files. NSH 0.8.0 `readFile` itself caps reads at 64 MiB; this feature stats at 20 MiB, rechecks after reading, and refuses changed-size content. A file that grows during reading may still consume up to the framework's own cap before rejection.

`readAttachment` owns bounded retrieval and integrity verification before returning `verified: true` with exact entry and file ID. The UI rechecks target epoch, entry identity, and complete file descriptor after awaiting. Only verified text or inert data/blob image sources are rendered. No arbitrary HTML, SVG attachment source or remote URL is executed. Unsupported preview types must reject with a useful error, not fabricated contents. Shared file metadata retains the validated final-author/SHA-256/path-name constraints of the message-files source.

`saveAttachment` is optional and returns `ActionReceipt` for the original target/entry. Its final signature has **no invented destination path**: `(target,entry,file) => Promise<ActionReceipt>`. The pinned generated NSH `nsh/index.d.ts` and `nsh/desktop.d.ts` expose Picker but no TSX FileDialog/SaveDialog export, although the Rust core has `file_dialog.rs::SaveDialog`. A real save implementation therefore needs the integrator to supply an existing supported save seam or a reviewed narrow framework/bridge addition. When absent, the page explicitly says the adapter has not saved locally, and does not show a pretend functional save button. When present, pending/Unknown save guards are identity-bound. Cancellation should return a classified NotSent result without a filesystem write.

## Composer accessory / dictation slot

```ts
composerAccessory?: (context: ComposerAccessoryContext) => JSX.Element

interface ComposerAccessoryContext {
  target: ChatTarget;
  getDraft(): ComposerDraftSnapshot;
  busy(): boolean;
  readOnly(): boolean;
  unknown(): boolean;
  disabled(): boolean;
  capture(): DraftInsertion | null;
  set(ticket: DraftInsertion, text: string): boolean;
  append(ticket: DraftInsertion, text: string): boolean;
}
interface DraftInsertion { target: ChatTarget; version: number }
interface ComposerDraftSnapshot { target: ChatTarget; text: string; revision: number }
```

`getDraft()` reads the actual captured target's draft, not a second voice draft or the current selected Bot. It returns detached target data and the current text/full-draft revision. `revision` is the same counter as `DraftInsertion.version`; every text edit (including the same string), quote cancellation/reselection, file edit and successful insertion advances it. The target contains the owning Bot, optional task/thread and selection epoch. Switching A → B → A requires a new epoch even if the saved draft is restored.

An accessory must call `capture()` when starting dictation, before awaiting, then call `append(ticket,text)` or `set(ticket,text)` with that original ticket on final completion. `set` replaces only text and accepts an intentional empty string; files and quote remain intact. A successful write consumes the ticket by advancing the revision. Intermediate recognition text belongs in voice's local preview. A rejected write must retain transcription in that accessory for user review rather than silently capture a new ticket, retry or auto-send. Append writes at the draft end, adding a newline when necessary; it does not pretend to know a stale caret position.

All writes recheck the mounted context's own target, current target/epoch, current full-draft revision, read-only capability, pending send, send review, Unknown and upload staging. The actual Composer additionally gates capture and completion while the picker or granted-file reader is busy. Disposing the Composer rejects even an otherwise current ticket. `busy()` covers submission/review and local attachment work, `readOnly()` reflects explicit `talk === false`, `unknown()` preserves the lane's existing send lock, and `disabled()` combines those locks with stale/unmounted context. Bot generation (`working`), offline drafting and missing legacy talk flags do not prevent local text editing; `talkFiles === false` preserves existing attachments without preventing text dictation. These rules do not change send/nonce/receipt policy or unlock Unknown by editing/switching targets.

The existing toolbar invokes `composerAccessory(context)` in its native View slot. The integrator owns voice, dependencies and the root binding; for example, pass `composerAccessory={context => <DictationButton ... />}` using the voice component's real props. Voice can use `getDraft()` for a text preview, `capture()` before `Speech.start`, and the same ticket after `Speech.result/end`. The chat slot contains no Speech import, recognition bridge, permission call, system operation or model request.

## Verification boundary

`tests/chat/session.test.ts`, `model.test.ts`, `uploads.test.ts`, and `accessory.test.ts` exercise production state/projection/read/accessory logic with fake ports and readers. `ChatPage.test.tsx` operates the actual TSX ChatPage through stable IDs/labels using `ChatFixture.tsx`, not a mirror UI. The fixture contains long Chinese, long code, attachments, approvals, decisions, streaming/queue, main/thread switching and a read-only thread. Its accessory explicitly simulates recognition data without invoking Speech or microphone permissions. All test timeouts for UI cases are 30 seconds. Fixture data and results are clearly labeled and do not contact Host, ACP, a model, the system picker, or clipboard.

No build, test execution, Host/native UI, screenshot, external AX or visual review was run by this worker, per the delegated unified-verification boundary. The fixture's text/interaction assertions do not establish layout correctness. The integrator must run the shared pinned-toolchain checks and actual rendered normal/narrow screenshots with model visual inspection before accepting wrapping, code overflow, file proportions, input growth, spacing and reachable controls. Existing frozen Rust UI/HostFlow/group keyboard/system capture/picker/clipboard directions remain frozen; this patch does not reset their failure counts.

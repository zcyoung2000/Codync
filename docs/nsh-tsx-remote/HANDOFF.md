# Remote/account TSX handoff

Task: `e7595e06-f6fe-46a4-94c6-d183b26f0e22`, source branch `codync/nsh-tsx-2`. This directory preserves the additive product/test patch, its input snapshots, and reconstruction evidence; the source branch contains the product files under `nsh-client/src/features/remote/` and `nsh-client/tests/remote/`.

Repository entry points: [RemotePage.tsx](../../nsh-client/src/features/remote/RemotePage.tsx), [contract.ts](../../nsh-client/src/features/remote/contract.ts), [test instructions](../../nsh-client/tests/remote/README.md), [input manifest](input-manifest.json), [patch](remote.patch), [reconstruction evidence](reconstruction.json).

## Deliverable and integration boundary

`RemotePage({client: RemoteClient})` is exported by `nsh-client/src/features/remote/RemotePage.tsx`. It has Account, computer access, SSH and Codync Cloud tabs. The main owner accepted a separate `RemoteClient` rather than extending the Bot-bound `FeatureClient`: the latter requires an online Host and selected Bot even for reads. A signed-out initialized local remote session must have a non-null scope so sign-in does not lock itself out. This module never imports the native extension, Rust UI, Electron, React, DOM or Node APIs.

The integration owner should expose the exact interface in `remote/contract.ts`, add one navigation route, and replace the existing Computers SSH/Cloud explanatory rows with a route to this page. Leave the existing local Host connect action in Computers. Network already implements network creation/join/invites and is intentionally untouched. Do not wire RemoteClient methods through FeatureClient's selected-Bot envelope or generic Host/Cloud dispatch.

At application startup, call `attachRemoteCallbacks(remoteClient)` from `remote/system.ts` once and register its returned disposer with the NSH app lifecycle. It must outlive page navigation. It uses the verified NSH `UrlScheme.on('open', ...)` directly, serializes at most 16 pending callbacks in memory, checks the current account attempt and exact application scheme, and sends only `finishSignIn`. The application manifest must claim its own callback scheme (not the Electron production scheme). The bridge must consume the current attempt/nonce once, never rely on URL shape as authentication. Do not also install a competing native exclusive scheme waiter. Browser opening uses official `openUrl` in TSX. Provider setup/offer links are restricted to HTTPS and OS open failures are displayed.

## Input baseline

- Own Git HEAD and main integration Git HEAD at capture: `e8d854a557babc74d00760ddf9f336c1b9678c96`.
- Main integration working tree: the separate integration checkout was read-only at capture. Its current TSX files were not represented by Git HEAD.
- Official NSH: `9a8afffa70042b74600217e0862ae7e364635e61`, tag `v0.8.0`, read from the integration tree's `.nsh/official-nsh-0.8.0`.
- Official Codync source tree, HEAD `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`. The manifest records actual working-file hashes, not just HEAD.
- `inputs/` captures only the minimal public shared TSX dependencies (contracts and eight UI sources) plus the integration TS config. It contains no generated declarations, build artifacts, runtime data, account config, credentials or official source tree. Other consulted inputs are hash-only in `input-manifest.json`.

`remote.patch` is the exact additive product/test/doc delta, with `SHA256SUMS` and a separate reconstruction receipt. It does not modify App, navigation, shared UI/contracts/store, nshm or ext. Reconstruction uses only patch application in this task's dedicated local artifact directory and byte-for-byte output hashing; it is not compilation or a UI test. Review `reconstruction.json` for actual results. The shared TSX inputs are carried as documentation snapshots because this worktree's HEAD predates them; importing these files into their live locations is the integration owner's job.

To regenerate the capture in a compatible additive task worktree, set `NSH_REMOTE_INTEGRATION_ROOT` and `NSH_REMOTE_OFFICIAL_ROOT`; `NSH_REMOTE_OFFICIAL_NSH_ROOT` can override the pinned NSH documentation checkout. Manifest source references are logical `origin:path` values, not machine-local paths.

## Native session contract (adapter-owned, not invented product endpoints)

`RemoteClient.scope()` is a tracked accessor returning an opaque native context epoch or null. A non-null signed-out local session is valid. It changes synchronously when account identity, managed Host identity, trusted signing identity, session lifecycle or selected remote context changes, including round trips back to the same account. Before a destructive identity transition starts, native must invalidate/lock old work. `revision()` is a tracked pulse for actual public projection changes (SSH state, requests, device list, account restore, Cloud inventory); reads must not increment it. Within a scope, `overview.revision` is a monotonic safe integer; a new scope resets comparability. TSX coalesces changes received during an in-flight read into one more read.

Every read input contains `expectedScope`; every output is `{scope,value}`. Every mutation contains `expectedScope` plus only the fields defined in `MutationMap`, and returns `{scope,id,outcome,message,value?,nextScope?}`. Native must reject unknown fields, unsupported actions, missing permissions, target revision drift and scope mismatch before side effects, and check again at the final side-effect boundary. The TSX policy repeats capability, exact target revision, challenge, fingerprint and request expiry checks. This is UI race protection, not the security boundary.

Mutation outcomes: `succeeded` means a verified terminal operation result; `failed` means a verified refusal; `notSent` proves nothing was sent; `unknown` means dispatch may have taken effect. A nonempty durable receipt ID is required except for a proven `notSent`. A thrown/malformed/mismatched response becomes Unknown. No mutation is automatically retried. One pending or Unknown operation locks the current scope; the ledger survives page remount for the same client. A missing receipt ID cannot be unlocked by guessing from a refreshed value. The native durable ledger must also survive client replacement/restart. `receipt` reads only the original operation; it must not resend it or recreate browser/pairing capabilities. Only the exact matching terminal receipt unlocks the UI.

Identity-changing `finishSignIn`, `signOut` and `deleteAccount` replies belong to the original scope. A verified success may identify `nextScope`; this directs a fresh projection read and never installs old user data in the new identity. A failed/Unknown reply cannot imply a successful new identity. Old Unknown receipts remain locked under the old scope; native final checks keep revoked epochs unusable. `beginSignIn` changes phase/attempt and revision, not account identity scope, so its one-time browser result can be consumed before a real login transition.

`overview` contains no browser URL, pairing URL/code, token, private key, raw SSH attachment or arbitrary service JSON. Public user/device/computer names are private account data and should not be logged either. `RemoteResult.message` is not rendered: the controller emits fixed action-specific diagnostics. Bound and sanitize any provider/Host/SSH detail strings before projection. Native is responsible for strict output schema validation.

### Five reads

| Adapter read | Input beyond expectedScope | Result / actual operation | Identity and side effects |
| --- | --- | --- | --- |
| `overview` | none | Exact `Overview`: current native session/account, managed cloudStatus/devices/requests, SSH public state, Cloud account and provider/machine inventory | Read-only projection; collection may GET official lists but must not restore credentials, register devices, start SSH, issue pairing codes or mint claims as a side effect of this call. Domain failures are projected separately; uncertain managed rows must become unmanageable, not remain actionable stale rows. |
| `sshConfig` | none | Exact `SSHConfig` | Read preference only while access is ask/denied. Only after explicit allowed preference may it read local ~/.ssh/config. Never resolve Includes outside a bounded official policy or connect a host. |
| `joinPreview` | computerId, revision | Opaque Preview token, exact account/computer revision, affected device names, namesKnown, expiry | Official Host `joinWouldRemove {userId}` is read-only (`host/src/api/remote.rs`); no `/v1/claims` call. Bind token to scope, current account, computer signing identity and names set. |
| `leavePreview` | computerId, revision | Same Preview shape | Official Host `devices {}` read. No unclaim or Cloud DELETE. A general warning may use namesKnown=false on older Hosts. Bind and expire server-side; recheck the exact impacted set before action. |
| `receipt` | receiptId | Original RemoteResult terminal/Unknown status | Current expectedScope plus original operation ID only. No new attempt, retry, capability recreation or inference from a projected setting. |

### Account and managed computer actions

| Adapter action | Exact official source and operation | Input/identity/permission/effect |
| --- | --- | --- |
| `beginSignIn` | `main/account.ts:270`; `nshm/remote/account.rs::begin_sign_in` | provider apple/google/github only, app-owned configured Clerk identity. Creates sign-in and prepares first factor. One-time `{attempt,url}` value only; URL is HTTPS, never logged/persisted in public projection or receipt reads. |
| `finishSignIn`, `cancelSignIn` | `main/account.ts::browserSignIn/signIn`; existing account runtime FinishSignIn/CancelSignIn | Exact attempt, secret callback only for finish. Verify resource ID, device token and rotating nonce server-side. Cancel invalidates attempt; late callbacks cannot sign in. Incomplete MFA/transfer returns verificationRequired, not signedIn. |
| `signOut` | `main/account.ts:318`; existing account.rs::sign_out | Exact verified userId. Revoke Clerk session, this installation's account device and private identity according to the reviewed adapter semantics; partial remote effects yield Unknown until reconciled, not fictional rollback. |
| `deleteAccount` | `main/account.ts:344`, DELETE Clerk `/v1/me` with current session ID | Current userId, explicit destructive UI confirmation. Delete account only after Clerk proof; local computers retain Bots/chats. Existing Rust AccountSession has no delete implementation; this is a native gap. |
| `setCloud` | Host `setCloud {enabled}`; `renderer/store/cloud.ts::setCloud/useOwnRelay` | Managed exact computerId/revision, online compatible Host. Enable requires account ready when joinsAccountOnEnable; if signed in requires join preview or explicit ownRelay choice. `accountChoice` is policy metadata, never forwarded to Host. |
| `setRelay` | Host `setCloudUrl {url,token?}`; `RelayFields.tsx` | Managed exact target, cloud enabled. url null restores default; omitted token preserves saved token; a supplied token is write-only and only for private relay. No raw endpoint/credential-bearing URL forwarding. |
| `setApproval` | Host `setApproval {approval:'code'|'auto'}` | Account-owned managed computer. Auto requires explicit full-control warning. |
| `setAssistants` | Host `setAssistants {enabled}` | Only where Host reports assistants boolean and an account owner; null hides unsupported control. Enabling warns Cloud can read assistant calls. |
| `joinAccount` | `renderer/store/cloud.ts::join`; Host cloudStatus/setCloud/claimSign, POST `/v1/claims`, POST `/v1/claims/{claimId}/complete` | Exact previewToken, current userId and managed target. Validate whole preview at final boundary, then execute bounded official claim sequence; partial enable/claim uncertainty is Unknown. No automatic retry. |
| `leaveAccount` | `renderer/store/cloud.ts::unclaim`; Host `unclaim {}` | Exact previewToken/managed target. Every authorized device loses access, including QR-paired devices. Native revalidates before dispatch. |
| `removeAccountComputer` | `renderer/store/cloud.ts::removeFromAccount`; DELETE `/v1/computers/{id}` | Exact account and listed revision. Only other, offline, non-cloud computers shown by official desktop; managed/online/cloud entries use their own flows. No invented connect button. |
| `pairingOffer` | Host `pairing {shortCode:true}`, `host/src/api/remote.rs:155` | Managed target; generates a new one-time code, wakes temporary relay and may register short code with official Cloud. Result `{computerId,pairingUrl,shortCode,expiresAt}` is ephemeral, not in overview. Short-code failure may still yield a valid link as official does. |
| `clearPairingOffer` | Existing runtime ClearPairingOffer | Clears local display capability, not a claim that the Host code is revoked. Closing/changing computer/unmount removes displayed secret; expiry clears without issuing another code. |
| `decidePairing` | Host `decidePairing` | Exact requestId/requestRevision/computer revision; compare current code, account, affected names and expiry. decline=>approve:false, approve=>approve:true with join omitted (only canJoin=false), phoneOnly=>approve:true/join:false (only canJoin && phoneOnly), joinAccount=>approve:true/join:true (only canJoin). |
| `decideAccess` | Host `decideAccessRequest {requestId,approve}` | Exact unexpired request revision; approval requires a nonempty six-digit code and explicit comparison confirmation. Native checks inspected request has not changed. |
| `revokeDevice` | Host `revokeDevice {key}` | Exact listed public key and managed target; immediately disconnects/revokes device. Any Cloud grant cleanup must have honest partial/terminal outcome. |

No direct/relay connect form was invented for account computers: the official desktop's Other computers list only displays state and offers offline removal. Underlying encrypted channel/Host attachment remains native-owned; SSH attachments must be integrated into the existing session/store without exposing token/baseURL raw objects to this page.

### SSH actions

Source: `shared/ssh.ts`, `preload/ssh.ts`, `main/ssh.ts`, `main/ssh-profile.ts`, `main/ssh-attempt.ts`, `main/ssh-command.ts`, `main/ssh-process.ts`, `main/ssh-config.ts`, renderer `SSHRow.tsx` and `SSHConfigSuggestions.tsx`.

| Adapter action | Exact input beyond expectedScope | Native behavior / effect |
| --- | --- | --- |
| `sshSave` | profile(host,name,user,port,identityFile,remotePort), existing=null or {profileId,revision} | Allocate new ID natively. Preserve learned computerId except official reset on changed host/port; no caller-controlled pin. Validate argument-safe host/user/ports and native absolute key path/file. Persist only nonsecret profile metadata, stop old tunnel if editing, connect as official save does. Saving is not proof of authenticated connection. |
| `sshRemove`, `sshConnect`, `sshDisconnect` | profileId, revision | Exact saved profile and current session. Remove disconnects and forgets profile, not remote files. Connect only from retryable idle/failed/notInstalled state; disconnect cancels attempt/backoff and terminates owned child/tunnel. Never run caller commands. |
| `sshTrustHostKey` | profileId, revision, challenge, fingerprints[] | Exact native-generated challenge + ordered displayed fingerprints must match pending key lines; write app-owned known_hosts (0600), then connect. Reject changed key/computer identity. No automatic trust. |
| `sshInstall` | profileId, revision | Explicit user confirmation, current notInstalled state, released host installer and POSIX remote shell only. Runs fixed official installer and Host service install then connects. Development/Windows shell states show manual install instructions; no sudo automation. |
| `sshConfigAccess` | access allowed/denied | User preference with explicit local config-read consent. Allowed reads config; denied does not. No network connection or key read. |

Known native gap: existing `nshm/src/remote/runtime.rs` does not implement SSH. The bridge owner must port the reviewed official OpenSSH process/shell/host-key/known_hosts/tunnel ownership logic; this page is not a substitute. Password/passphrase entry, arbitrary SSH commands, public ports or agent forwarding are not supported by the official flow and have no input here.

Public NSH FileDialog was not found in the pinned documentation/types searches; this direction stopped without running any system picker. Main explicitly accepted a full absolute-path Field plus ssh-agent default, with native stat validation, and a future owner may use a verified path-dialog API. This UI never reads or uploads key contents. No path-picker completion is claimed.

### Cloud machine/provider actions

Source: `renderer/store/cloud-computer.ts`, `renderer/lib/cloud-computer.ts`, `CodyncCloudSection.tsx`, `CloudKeySheet.tsx`, `NewCloudComputerSheet.tsx`, Cloud routes `cloud-computers.ts` and `cloud-credentials.ts`.

| Adapter action | Fixed official operation | Input/permission/effect |
| --- | --- | --- |
| inventory in `overview` | GET `/v1/cloud-computers` | Signed-in current account; fields cloudComputers/available/limit/providers. Source provider IDs/instructions/plan/key status from server; no invented provider/price/region list. |
| `cloudSaveKey` | PUT `/v1/cloud-credentials/{provider}` `{key}` | Listed provider only. Write-only key, trimmed/cleared immediately before submission. Official Cloud verifies and seals key; return only hint/problem/blocking, no secret echo. |
| `cloudRemoveKey` | DELETE `/v1/cloud-credentials/{provider}` | Listed provider with saved key and no machines on it. Server 409 retained as refusal. Does not revoke key at provider. |
| `cloudCreate` | POST `/v1/cloud-computers` `{provider,name}` | Available account, loaded limit, space under quota, listed provider credential not blocking, name trimmed max64 UTF-16 units. Creates paid provider resource; explicit Create in cost-explaining dialog. No retry after uncertainty. |
| `cloudRename` | PATCH `/v1/cloud-computers/{id}` `{name}` | Exact machine revision/current account, max64 name. |
| `cloudDeleteSnapshots` | DELETE `/v1/cloud-computers/{id}/snapshots` | Listed machine, snapshots!==false, not preparing (computerId null and state not failed). Explicit irreversible warning; 409 while sleeping remains a refusal. |
| `cloudDelete` | DELETE `/v1/cloud-computers/{id}` | Exact listed machine revision/current account and destructive confirmation. Deletes machine, Bots/files/sign-ins and snapshots/backups. |

Cloud machine APIs exist upstream but the existing nshm CloudClient only exposes generic request/device/computer/claim helpers. Required typed allowlisted native wrappers are pending. Do not expose generic CloudClient.request through this seam.

### Required bounded native work

These are adapter limits, not claims about existing implementation: max32 admitted jobs plus unacknowledged receipts per session; one mutation at a time per remote scope; no mutation retry; overview collection concurrency max4; connect timeout5s and individual HTTP20s (existing Rust defaults); whole overview≤30s, read response≤4MiB, domain lists≤500 with explicit failure instead of silent truncation; ≤100 SSH profiles and ≤500 config suggestions, config bytes≤1MiB/depth≤8; stdout/stderr tails≤16KiB after credential redaction; provider/Host message fields≤4KiB; callback≤16KiB; pairing/nonce/browser capabilities retained only for their official lifetime; profile/receipt lists bounded with explicit admission refusal. SSH connect≤60s and install≤300s, with cancellation and child/port ownership verified; install/connect are asynchronous operations whose status updates revision. Record explicit operation admission and terminal evidence, not just “queued”, as success. Disconnection/save commands may succeed while subsequent connection fails; their labels/status must preserve this distinction.

Existing runtime MAX_JOBS=32 and MAX_EVENTS=128, account timeout20s and bounded HTTP reads are source evidence. The stronger per-action adapter limits above need bridge implementation/review; they were not executed here. Official automatic SSH retry is transport recovery after a connection, not permission to replay any UI mutation/installation/claim.

## Feature matrix and verification

| Feature | Official source evidence | TSX delivered | Native/bridge status | Verification here |
| --- | --- | --- | --- | --- |
| Sign in/cancel/callback/sign out | AccountService + existing AccountSession/runtime | AccountPanel, system callback router, one-time browser opening | Existing Rust primitives; exact RemoteClient wrapper pending | State/UI cases authored; not run |
| Delete account | AccountService DELETE /v1/me | Explicit confirmation and scoped action | Missing Rust delete action/wrapper | Cases authored; not run |
| Managed Cloud/relay/membership | ComputersView, Host remote API, cloud store | Scope-aware target selector, relay, impact preview, join/leave | Existing partial local runtime; general managed target/adapters pending | Cases authored; not run |
| Phone pairing and account approvals | PairingCode/PairingRequestPrompt/ApprovalSheet | Short code/link expiry, exact code/name comparison, request decisions | Existing pairing/local worker; strict revision adapters pending | Cases authored; not run |
| Authorized devices | AuthorizedDevicesSection / devices/revokeDevice | Device list and revocation confirmation | Existing local calls; target adapter pending | Cases authored; not run |
| SSH profile/consent/host key/connect/install | shared/ssh + main SSH implementation | Full editor, per-state actions, host fingerprint confirmation, config consent, manual Windows/dev/linger instructions | SSH implementation absent in current nshm | Cases authored; not run |
| Account computer list/removal | cloud store + ComputersView | Official offline removal, older identity/sleep states | Typed Cloud wrapper pending | Cases authored; not run |
| Provider credentials/cloud machines | CloudComputerModel + fixed upstream routes | Provider instructions/plan/key errors/quota, key CRUD, create/rename/snapshot delete/machine delete | Typed wrappers absent | Cases authored; not run |
| QR rendering/path dialog | Electron QRCode/chooseKey | Accepted short-code/link and absolute-path alternatives | No QR renderer/path dialog connected | Explicit remaining gap, not claimed complete |
| Network | Existing integration NetworkPage | No duplicate implementation | Existing owner's responsibility | Not touched |

No isolated build, check, test, Host, UI, screenshot, picker or clipboard command ran. No real authentication, SSH connection/install, account/production setting change, Keychain or paid-model access ran. No subagent was spawned. UI final acceptance remains with the integration owner: run the authored structured tests and inspect real rendered screenshots with model vision. Neither source inspection nor reconstruction establishes typechecking, functional end-to-end behavior, layout correctness or aesthetics.

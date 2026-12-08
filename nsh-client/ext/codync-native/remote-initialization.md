# Remote initialization and callback integration

This follow-up supersedes the initialization paragraphs in the previous frozen Remote contract; it is a static candidate, not runtime acceptance. Keep the Remote product entry disabled. The Remote test direction reached its inherited three-attempt limit. No fourth attempt, real authentication, Keychain read, Host/Cloud operation or UI validation was performed. The previous frozen Session/chat/Remote artifacts remain unchanged.

## Exact exports and initialization

The class is `RemoteSession`, independent of Chat `Session` and selectedBot. Its constructor is now inert: no worker, files, credentials, environment lookup or network. New synchronous methods are `configureRemote(body):JsonValue` and `startRemote():JsonValue`; the existing methods are `poll`, `readRemote`, `mutateRemote`, `acknowledge`, `close`, and framework disposal.

For `nsh-client/src/app/remote.ts`, the approved static startup import/call is:

```ts
import { RemoteSession } from "codync-native";
import accountConfig from "../../account-config.json";

const remote = new RemoteSession();
const configured = remote.configureRemote({
  environment: accountConfig.environment,
  clerkPublishableKey: accountConfig.clerkPublishableKey,
  cloudURL: accountConfig.cloudURL,
  callbackScheme: "dev.codync.desktop.nsh",
  bundleId: "dev.codync.desktop.nsh",
});
```

There are exactly five required string fields, with no outer config/body envelope or expectedScope. Extra fields are rejected; do not spread an expanded JSON object. JSON input is limited to 4KiB. Native pins environment=`main`, both identity fields=`dev.codync.desktop.nsh`, and the exact bundled public-key SHA-256. The reviewed public config source SHA-256 is `1475c007d740ed6218cfa6e443272d9d0f7a8d961c95bf2c36c0d1b58a151b43`. No public-key value is echoed. Key/environment/origin rotation requires updating the reviewed native pins with the packaged public JSON. There is no CODYNC_CLERK_PUBLISHABLE_KEY/CODYNC_CLOUD_URL fallback, user/Host override or secret field in this path.

The only Cloud origin is `https://api.codync.dev`, effective port 443. Accepted raw spellings are precisely that string, its trailing slash, and explicit `:443` with/without trailing slash. Native additionally parses/checks scheme, host, full origin, effective port, path, userinfo, query and fragment. HTTP, arbitrary hosts/ports, loopback, credentials including empty `@`, paths/dot aliases, percent escapes, backslash, query, fragment and whitespace are refused. The hostname comes from the reviewed build config, not an environment-name guess.

`configureRemote` does no IO, does not restore/login/connect, and returns:

```ts
{ ok: true, configured: true, active: false, configuration: {
  environment: "main", cloudURL: "https://api.codync.dev",
  callbackScheme: "dev.codync.desktop.nsh", bundleId: "dev.codync.desktop.nsh",
  callbackURI: "dev.codync.desktop.nsh://callback"
} }
```

Identical valid calls are idempotent; active reflects whether explicit activation already occurred. Invalid configuration throws a fixed diagnostic without sending anything. Configuration cannot replace an account, rotate scope, restart a worker or reopen a closed instance.

Only `startRemote()` activates the configured instance: it starts one bounded native worker and returns `{ok:true,configured:true,active:true}`. It requires valid prior configuration, is idempotent, and never silently retries initialization. Account restoration/secure-store access and managed Host/Cloud refresh may then happen on the worker. The return proves only local worker activation, not account/ledger/Host readiness; failures arrive through poll.error. **Do not invoke it until Remote acceptance is explicitly resolved.** Configure-only app startup is independent of activation and does not authorize service operations.

## Poll, scope and envelopes

Inert poll is `{scope:null,revision:0,locked:false,starting:false,error:null,receipts:[],configured:boolean,active:false,closed:false}`. Configuration alone manufactures no scope. On activation the backend initially reports scope=null/starting=true; after local ledger initialization it publishes a genuine opaque scope even while signed out. Null is not a signed-out state. The wrapper augments active backend poll with configured/active/closed. Keep one long-lived instance; do not reconstruct it per page/read/click.

Track scope and revision in the app poll loop. Poll is cache-only; reads do not increment revision. Discard ordinary read results whose captured scope changed, while preserving original receipt identity. Host online and selectedBot are not Remote admission gates. Read/action bodies remain exact per the existing method matrix:

```ts
remote.readRemote("overview", { expectedScope });
remote.readRemote("receipt", { expectedScope, receiptId });
remote.mutateRemote("finishSignIn", { expectedScope, attempt, callback }, label);
remote.acknowledge({ expectedScope, originalScope, receiptId });
```

Reads return `{scope,value}`; stale/closed reads are rejected at consumption. Receipt reads have the currently authorized outer scope and the original operation scope in value.scope. Mutations return `{scope,id,outcome,message,value?,nextScope?}` at the durable completion boundary. Local refusal before dispatch returns id=""/notSent. Admission/queueing/configuration/activation never mean succeeded. Allocated uncertain operations remain unknown; pending/unknown lock further mutations and cannot be ACKed or inferred successful from a fresh row. ACK removes only the exact succeeded/failed/notSent terminal metadata. Identity mutation admission invalidates the old public scope synchronously. Only a verified transition may return nextScope; its receipt still belongs to the original scope. Ambiguous identity transitions can seal scope; generic Unknown reconciliation remains unsupported.

The five read names and action matrix in remote-contract.md otherwise remain unchanged, as do worker/read/receipt budgets and durable recovery policy. No arbitrary Host/Cloud route, URL, header or body is exposed. SSH remains unsupported.

## Exact callback and listener lifecycle

The full redirect URI is `dev.codync.desktop.nsh://callback`, while callbackScheme is only `dev.codync.desktop.nsh`. Official account.ts supplies the redirect to Clerk creation/preparation and verifies rotating_token_nonce against the current sign-in resource. The native validator checks the whole callback target before admitting a retained mutation: exact lowercase scheme, exact callback authority, optional single trailing slash, no credentials/port/fragment/extra path/dot aliases/backslashes/whitespace, maximum 16KiB. Query parameters are allowed for the upstream flow; at most one decoded rotating_token_nonce is accepted, nonempty and at most 4096 bytes without whitespace/control characters. Encoded duplicate nonce names are duplicates. Other query fields are ignored, never identity proof. AccountSession still checks current attempt, Clerk resource ID, device token/nonce and authenticated response; URL shape alone never signs in.

There is no new native OS URL listener or native attachRemoteCallbacks export. Reuse the delivered TSX `features/remote/system.ts::attachRemoteCallbacks(client)`, which uses the real v0.8 `UrlScheme.on("open",({url})=>...)` API and returns an unsubscribe function. Official nsh-core runtime/url_scheme.rs documents untrusted claimed links and buffering at most 16 while no listener exists. Keep `nsh.json` schemes=["dev.codync.desktop.nsh"], already present in the supplied integration build.

After explicit accepted activation, install exactly one app-lifetime listener before initiating browser sign-in and retain its disposer. The controller refreshes the current overview, forwards only the current waitingForBrowser attempt with captured expectedScope, and native rechecks it at dispatch. Never derive attempt/scope from URL or reuse an old identity. Browser open stays with official TSX platform API. No URL, nonce, browser capability or pairing link enters logs/overview/adapter persistence. A cold callback without a current native attempt is ignored; browser-flow resume after process restart is not implemented.

Teardown order: unsubscribe callbacks, stop adapter polling/discard projection consumers, call close, then framework disposal if app-owned. Close is idempotent and terminal, clears retained configuration, immediately invalidates backend scope and signals bounded worker exit without engine-thread join. It cannot be reopened. In-flight receipts retain old identity/uncertainty; teardown never proves completion or permits replay.

## Validation boundary

This follow-up adds three pure configuration/callback boundary tests, **not executed** under the inherited Remote breaker. No new compiler/Clippy/QuickJS/Runtime pass is claimed; only static formatting and offline patch reconstruction are performed. Earlier 9/9 applies to an older candidate. Latest Cloud/impact/signOut behavior, actual callbacks, SSH, Unknown recovery, TSX integration and native visuals remain unaccepted. Upload/quote/approval/queue/Library behavior retains the prior frozen chat evidence. uploadChunk export presence alone is not a protocol capability proof for queue or any future version; use an explicitly pinned accepted stage/capability contract.

# Session computer name projection

## Official behavior

- `apps/desktop/src/renderer/store/bot-mirror.ts::hostName` is `hello?.name ?? computer.name`.
- `apps/desktop/src/renderer/store/app-model.ts` creates the local fallback Computer as `{id: local.computerId, name: 'This computer', ...}` when no cached Computer is available.
- `apps/desktop/src/renderer/store/bot-sync.ts` applies the Host `{type:'name',name}` event through `setHostName`; `host-client.ts::HostEvent` declares that exact shape. The event is scoped by its live Host event stream and carries no Bot ID or event revision.
- `host/src/api/host.rs` returns both `computerId` and the computed `name` from `/api/hello`. `host/src/api/events.rs::events_stream` includes `computerId` in the stream's initial `hello` event but not the name. `host/src/remote/managed.rs::computer_name` uses the user's local name or OS hostname for a regular computer and the Cloud name for a managed Host; `rename` emits the live `name` event.
- The desktop marks Host `2.50.0` as the first version with `setComputerName`; an older Host may omit `hello.name` and has no live rename event. This native Session remains local-Host-only; it does not implement Cloud/Remote computers.

## Native Session API

`session.poll().snapshot.computer` is either `null` or `{id:string,name:string}`. It is not tied to the currently selected Bot, Thread, or history generation. Its outer owner is the current `sessionId` from the same poll envelope.

The current local SSE `hello.computerId` establishes the computer identity. The Session immediately exposes the official local fallback `name: 'This computer'`, then makes one bounded, read-only `/api/hello` call on the already authenticated loopback Host connection. It replaces the fallback only when the response's `computerId` exactly matches the stream identity. `Session.read('hello', ...)` also projects `computerId` and `name` for callers that need an explicit read.

Each new SSE `hello` advances a private computer-identity generation and resets the displayed name to the fallback before rebasing from `/api/hello`. A response is discarded if that generation changed or its computer ID does not match. A live `name` event updates the current stream's computer only when the Session already has an identity; it never mutates Bot state, the chat selection generation, or history. A `resync` reconnect gets a new `hello` and repeats the bounded rebase.

The projected ID is limited to 256 UTF-8 bytes and a name to 4096 UTF-8 bytes; a missing, empty, or oversized Hello name uses the official local fallback, never truncation. An invalid live `name` event is ignored and leaves the last valid value unchanged. If the stream has no valid computer ID, `computer` is `null`; consumers must not infer a computer from a Bot name, path, or stale Session.

## Lifecycle and boundaries

- Name updates remain within the current Session's local Host event stream; the `sessionId` fence prevents a response from one Session being reused by another. The private identity generation also fences a late `/api/hello` against a reconnect or newer name event.
- The `computer` object is one bounded top-level poll field. The existing 2 MiB poll limit, per-Bot 16 KiB limit, 200-Bot limit, and truncation behavior are unchanged. It does not add a Host route, writable setting, Remote capability, or credential store.
- The event-loop `/api/hello` rebase uses the already-read loopback Host token and a 10-second client timeout. `Session.close()` prevents a new rebase and cannot interrupt a synchronous HTTP request already in progress; the event-loop result is discarded after shutdown. A manual `refresh` remains on the existing command-worker lifecycle and can finish as retained presentation after close; a closed poll is not evidence that the Host stayed current. There is no separate cancellation handle or guarantee that an in-flight request is interrupted immediately.
- A `name` event has no independent cancellation or replay receipt. If it is missed while disconnected, the next stream handshake and `/api/hello` rebase the display value.

## Native integration

```ts
const state = session.poll();
const computer = state.snapshot?.computer ?? null;
const groupingName = computer?.name ?? null;
```

The caller must first validate the `unknown` JSON shape and keep it bound to the same `sessionId`; when `poll()` returns `busy` or is closed, it must not reattach a prior Session's computer value. The one-shot `read('hello')` response remains generation-bound by the existing read envelope; live grouping should consume `poll().snapshot.computer` so `name` events are observed.

# Native Library artifact open

This is a separate, explicit local OS-open action. It is not part of the generic file-save bridge, does not expose a path or URL to TSX, and does not add a Host mutation or generic `openUrl` capability.

## API

```ts
type OpenArtifactRequest = {
  requestId: string; // caller-created UUID, single-use per Session
  botId: string;
  generation: string; // current Session.poll().generation
  artifact: {
    id: string;
    botId: string;
    entryId: string | null;
    title: string;
    size: number;
    sha256: string;
    createdAt: number;
    updatedAt: number;
    rev: number;
  };
};

session.openArtifactInBrowser(body: OpenArtifactRequest): Promise<OpenArtifactResult>;
session.cancelArtifactOpen(requestId: string, generation: string): boolean;

type OpenArtifactResult = {
  method: 'openArtifactInBrowser';
  sessionId: string;
  requestId: string;
  generation: string;
  botId: string;
  artifactId: string;
  target: { botId: string; artifactId: string; size: number; sha256: string };
  outcome: 'opened' | 'cancelled' | 'failed';
  reason?: 'requestCancelled' | 'sessionClosed' | 'scopeChanged';
  context?: {
    online: boolean;
    historyGeneration: string;
    selectedBot: string | null;
    selectedThread: { botId: string; taskId: string; threadId: string } | null;
  };
  error?: { code: 'read' | 'integrity' | 'temporaryFile' | 'systemOpen'; message: string };
};
```

The generated binding uses the established opaque JSON boundary:

```ts
export declare class Session {
  openArtifactInBrowser(body: unknown): Promise<unknown>;
  cancelArtifactOpen(requestId: string, generation: string): boolean;
}
```

The caller supplies a new UUID for each deliberate action. One open may be active per Session and at most 4096 distinct request IDs are accepted in that Session. A successful receipt means NSH `open_path` returned `Ok(())`; it does not prove that a browser launched, rendered the HTML, or finished loading it. The OS opens the path with the default application for `.html`; if another app is configured as that handler, NSH does not override that choice.

## Verification and OS open

1. Validate the exact request shape, UUIDs, Bot ownership, decimal Session generation, artifact metadata and the existing 5 MiB artifact size bound. Extra path, URL, bytes, shell arguments or permission fields are rejected.
2. Reuse only `Session.read('readArtifact', {botId,generation,artifact})`. Require the exact Session/generation/Bot/request/target envelope and verify the complete decoded bytes against the artifact SHA-256. The existing bridge checks canonical Library membership before and after reading. No open action is submitted before full verification.
3. Recheck the captured main-chat Session/Bot/context. Write only the verified bytes to a private per-process temporary directory, at the stable `<artifact-uuid>.html` name using a private partial file and same-directory rename. Unix permissions are 0700 for the directory and 0600 for each file. The path is absolute and remains native-only.
4. Recheck cancellation and the captured context, then submit `nsh_core::element::open_path(path)`. Its result is the OS/runtime receipt; raw platform error text and the absolute path are not returned to TSX.

The unique per-process temporary directory is retained because the receiving application can read the file after the native call returns. Reopening the same version reuses its file; a newer version atomically replaces the same artifact path, matching the official stable `<id>.html` naming behavior. A browser already using that path may observe the newer bytes if it reloads. There is no native API to revoke or clean a file after it has been handed to the OS; the OS eventually clears the temporary directory.

## Cancellation and gestures

- `cancelArtifactOpen` is idempotent while the exact request remains active and before the OS open request starts: it returns `true` when cancellation is in effect and prevents future file-open dispatch. If a complete verified temp file was already prepared, it may remain. The call returns `false` for a mismatched/absent request or after opening has started.
- Dropping the native Rust Future marks pre-open work cancelled and uses the existing cancellable `PendingRead` wait. An already-running synchronous Host call can still finish to its existing deadline, but the cancelled consumer does not proceed to disk or OS open. `Session.close()` applies the same pre-open cancellation. The extension runtime's JS Promise abandonment or TSX component unmount is not proven to drop this native Future; TSX must call `cancelArtifactOpen` explicitly when it retires the action. None of these operations can dismiss or revoke an OS application launch already submitted.
- If the Future is dropped after `open_path` is submitted, the OS may still accept the request while the caller loses the receipt. This outcome is ambiguous; do not automatically retry. A new attempt must be an explicit user action.
- TSX must invoke `openArtifactInBrowser` only from the Library's explicit Open-in-browser menu/button press; never from load, render, background refresh or an artifact document. NSH 0.8.0 exposes no trusted recent-user-gesture token to a `Session` class, so this native API cannot independently attest that a caller event was a real or recent gesture. The native contract therefore does not claim Electron's main-process gesture proof for this separate menu action.
- The current `codync-artifact-view` native policy allows only its initial `about:blank`/`about:srcdoc` document navigation and blocks all later navigations/popups. Keep that fail-closed policy. This stage does not add external-link handling or claim to reproduce Electron's one-click/one-link, one-second viewer gesture fence. If artifact-frame external links are later enabled, they need a separate native view/runtime gesture contract; `openUrl` cannot be used for `file:` or `data:`.

## Errors, platform and non-goals

- `read` means the existing authorized Library read failed or its exact response identity changed. `integrity` means bytes, size, encoding or SHA did not match. `temporaryFile` means the private verified local file could not be prepared. `systemOpen` covers the NSH `open_path` error, including a platform without file-request support or no handler; the exact OS error is not exposed.
- NSH 0.8.0 `open_path` documents the platform default-app open operation and returns `Answer<Result<(), String>>`. The native API does not invoke a shell, accept caller paths, issue `file:`/`data:` URLs, launch a Host/Remote call or change `nsh.json` capabilities.
- Rust tests cover request validation, stable-path file persistence/replacement, integrity and session fencing, cancellation gate and per-Session request fencing. They do not call `open_path`, a browser, Host or UI. The actual OS default-handler behavior and non-macOS platform support remain runtime-unverified.
- Unlike Electron's `shell.openPath`, NSH's `open_path` returns through its embedding runtime's `FileRequest::OpenPath`. The `opened` outcome is exactly that runtime's successful return, not browser-specific evidence.
- This capability does not authorize Bot FileRow saves, Library attachment downloads, `openInBrowser` from artifact frames, external URL opening, general filesystem writes, arbitrary HTML, or Remote operation. Bot FileRow reading remains the separate 20 MiB-limited [`library-file-read-contract.md`](library-file-read-contract.md); Save as HTML remains the separate [`save-bridge-contract.md`](save-bridge-contract.md).

## Source evidence

- Official Electron `apps/desktop/src/renderer/store/artifacts.ts::openInBrowser` reads the newest artifact bytes, then calls `window.codync.artifacts.openInBrowser(artifact.id, bytes)`.
- Official Electron `apps/desktop/src/main/artifacts.ts` checks the UUID/byte type, writes `<temp>/codync-artifacts/<id>.html`, then calls `shell.openPath(path)` and rejects a nonempty error.
- The same Electron file mediates artifact-frame external navigation; `shared/artifacts.ts::followsUser` requires an input after viewer load and less than 1000 ms old, consumes one input, and main process accepts only `http`, `https` or `mailto`. This Native Session API does not claim to port that separate frame gesture gate.
- NSH 0.8.0 `nsh-core/src/element/ambient.rs::open_path` opens an absolute local path in its default app and resolves `Result<(), String>`; `core/components.rs` rejects relative paths and reports when the platform has no file-request support. `open_url` explicitly refuses `file:` and `data:`.

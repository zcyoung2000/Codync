# NSH TSX rewrite: verified architecture

The active client is `nsh-client/App.tsx`, executed by QuickJS. `nsh.json` has `entry` and a local nshm dependency in `ext/codync-native`; it has no Rust UI `root`. The unused Rust UI package and its dedicated QA drivers have been removed after checking they match saved Git source; [cleanup and recovery](nsh-tsx-cleanup-20261207.md) lists the exact scope. No native registration exports an App component.

This describes the chosen source architecture. Actual runnable integration, verification budgets and missing capabilities are recorded in [nsh-tsx-status.md](nsh-tsx-status.md); a written entry does not establish a working product build.

## Official sources

Installed CLI: `nsh 0.8.0 (9a8afff)`. Verified Git tag: `v0.8.0`, full commit `9a8afffa70042b74600217e0862ae7e364635e61`. The public website follows the latest release (v0.8.1 also exists); exact signatures are checked against the pinned source and generated declarations, not assumed from the website.

- [Project structure, at v0.8.0](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/project-structure.md): entry/mount/Window, dependencies and ext layout.
- [nshm](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/nshm.md): native_module exports and build/import.
- [Official mixed guide](https://github.com/longbridge/nsh/blob/v0.8.0/skills/nsh/references/mixed.md): module/class signatures, JsObject/JsonValue, async engine tasks, blocking work, listeners and disposal.
- [Rust exports example](https://github.com/longbridge/nsh/tree/v0.8.0/examples/rust-exports): class, callback, async Instance and reactive read-only state.
- [Components](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/jsx-and-components.md), [reactivity](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/reactivity.md), [layout](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/layout.md), [forms](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/forms-and-keyboard.md): components run once; signals are called in bindings; Input onChange receives `{value}`; List rows use accessors and are recycled.
- [Desktop](https://github.com/longbridge/nsh/blob/v0.8.0/website/modules/nsh-desktop.md): Window/titleBar/controlsOffset, menus and application lifecycle.
- [System APIs](https://github.com/longbridge/nsh/blob/v0.8.0/website/modules/nsh.md): Clipboard, Picker, Storage, openUrl and URL callbacks. Use these directly in TSX. Generated v0.8.0 declarations expose `Picker.pickFiles` with `PickedFile {file:File|null,name,type,size,status}`; they do not expose FileDialog/SaveDialog to TSX. A Rust `SaveDialog` implementation is not proof of an importable TSX system-saving API. Optional camera/location modules come from official nsh-extra features, not a custom Codync bridge.
- [Testing](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/testing-and-trace.md) and [packaging](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/packaging.md): real headless QuickJS + native platform tests, package tools, screenshots.
- [Coding](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/coding-guides.md) and [design](https://github.com/longbridge/nsh/blob/v0.8.0/website/docs/design-guides.md): semantic theme tokens, app-owned controls above nsh/base, lifecycle, focus, virtualized lists and visual review.

## Ownership

TSX: every product screen, navigation, drafts, filters, dialogs, visual selection and system UI calls. Rust: official Host HTTP/SSE, encrypted channel/account, identity-bound read workers, durable receipt/nonce and bounded native file operations. The official Rust Host remains authoritative for agents and Bots. No entire Rust App is wrapped as a TSX component.

The initial smoke entry calls the real Rust SHA-256 function and displays its exact result. This checks actual bundling, generated types, QuickJS import and command execution before feature migration.

## Preserved failure boundaries

The three old Rust UI compile attempts are frozen: the logs in the source reference `.nsh/validation-native/thread-creation-options-20261207/` report E0106/E0631, then E0507/E0597/E0382, then moved `find_owner`. They do not prohibit compiling the new ext-only module. HostFlow/group keyboard routing, system picker/clipboard and system capture remain frozen at their existing scopes; no permission-setting changes or equivalent UI retries are authorized by this rewrite. New TSX structural checks do not establish native visual correctness.

Bootstrap check attempt 1 failed because the clean worktree lacked the ignored official-electron pure crypto source dependency. A local ignored symlink now points to the specified read-only official snapshot. No official source was modified. The corrected check is a second attempt, with its original log retained. Other verification results are recorded separately as they run.

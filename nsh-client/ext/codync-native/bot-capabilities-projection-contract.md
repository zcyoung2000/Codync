# Bot capability projection

This contract defines bounded, read-only fields added to the existing native projection. It does not add commands, Host routes, writable Bot fields, Runtime or Snapshot state, TSX adaptation, or Session name-event handling.

## Official sources

- `host/crates/agent/src/backends.rs` emits `curated` on backend catalog rows; `apps/desktop/src/renderer/views/marketplace/MarketplaceView.tsx` admits an Agent when `available || installed === true || curated === true`.
- `host/src/hub/sync.rs::Hub::bot_json` adds Bot runtime fields, derives `gitRepo` from the Host's default project repository check, and places the actual `compaction` and `compactionTokens` values in the Bot payload. It also serializes `fastModeSupport` and `fastModeIssue` from the Host runtime.
- `host/crates/agent/src/acp/models.rs::model_catalog` returns the catalog's `fastMode` boolean. The desktop's `AgentModels` type marks that field optional for older Hosts.
- `apps/desktop/src/shared/fast-mode.ts` and `docs/features/marketplace.md` describe `unknown`, `offered`, `unsupported`, and `refused`; the last state may include the agent's issue text.
- `apps/desktop/src/shared/models.ts::CompactionThreshold` includes `nearLimit`; `CompactionSizes` is `{min,max,step,presets}`. `host/crates/memory/src/compaction/threshold.rs::sizes` supplies the size window, and `apps/desktop/src/renderer/lib/compaction-options.ts` consumes its ordered presets.
- `apps/desktop/src/renderer/views/bots/BotEditorView.tsx` gates the thread-worktree control on no `hello.projects` capability, `gitRepo === true`, `!managedWorkspace`, and `threadWorktrees !== null`.

## Fields

| Native output | Accepted value | Absence and invalid input |
| --- | --- | --- |
| `hello.backends[].curated` | An explicit boolean, including `false`. | Omit when missing or not a boolean; never synthesize `false`. |
| `poll.snapshot.bots[].config.gitRepo` | An explicit boolean from the Host. | Omit when missing or not a boolean; never derive it from `cwd`, project paths, or other flags. |
| `poll.snapshot.bots[].config.fastModeSupport` | Exactly `unknown`, `offered`, `unsupported`, or `refused`. | Omit missing or unrecognized values; do not turn absence into `unsupported`. |
| `poll.snapshot.bots[].config.fastModeIssue` | `null` or a UTF-8 string of at most 4096 bytes. | Preserve explicit `null`; omit missing, non-string, or over-limit values. |
| `read('agentModels', ...).value.fastMode` | An explicit boolean. | Omit missing or non-boolean values; do not copy this catalog capability into `hello`. |
| `poll.snapshot.bots[].config.compaction` | Preserve the exact Host value, including the symbolic string `nearLimit`. | `BOT_FIELDS` is unchanged and already includes `compaction`; `config_field` accepts exactly `null`, `off`, `early`, `nearLimit`, or the existing positive integer form. No other string alias is admitted. |
| `poll.snapshot.bots[].config.compactionTokens` | `null`, or an exact object with `min`, `max`, `step`, and `presets`; numeric fields are positive safe integers, `max >= min`, and `presets` is an array of at most 100 strictly increasing safe integers within `[min,max]`. | Preserve Host `null`; omit missing. Omit the whole object if it has extra/missing keys, unsafe/non-integer values, invalid bounds, unsorted/out-of-range presets, or too many presets. Never synthesize a window or repair/reorder Host data. |

The safe-integer ceiling is `Number.MAX_SAFE_INTEGER` so JavaScript consumers do not lose token-count precision. The projection preserves a valid preset order and does not infer step alignment or additional menu options.

## Boundaries

The capability fields remain response-only; `BOT_FIELDS` is unchanged and no capability field is made writable. The existing per-Bot 16 KiB, 200-Bot, and 2 MiB poll budgets and truncation behavior remain in force. `hello` keeps its existing public-result ceiling. Missing, omitted, or truncated fields cannot establish a capability. `nearLimit` is the one explicit `compaction` write literal, not a capability field or a guessed numeric threshold; the Host owns its dynamic calculation.

Session `hello.name ?? computer.name` and `name`-event lifecycle are defined in [`session-computer-name-contract.md`](session-computer-name-contract.md), not in Bot configuration fields.

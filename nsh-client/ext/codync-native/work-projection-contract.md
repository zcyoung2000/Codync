# Read-only Work Projection

This contract extends `feature-contract.md` for the task rows already carried by each projected Bot. It adds no Host route, mutation field, Runtime state, or TypeScript-owned API.

## Location and fields

The fields are projected at `poll().snapshot.bots[].config.work[]`:

| Field | Source and projection semantics |
| --- | --- |
| `folder` | Official task `folder`, the thread's current folder when one is known. Copy a string or explicit `null`; omit malformed values and preserve absence. It can be a subfolder inside the worktree. |
| `ownFolder` | Copy only an explicit boolean. Official Host sets it to `true` for a task folder created for a thread without a Bot; it may be absent for ordinary folders or older hosts. Never infer it from a path, Bot kind, or selection. |
| `worktree` | Preserve explicit `null`; otherwise project only an object with both string fields as `{branch,path}`. The pair identifies the official task worktree. Do not split it, synthesize one side from `folder`, or expose `cwd`, `base`, `left`, or other raw fields. |
| `endedAt` | Copy a Host integer timestamp or explicit `null`, without conversion. Omit malformed values or preserve absence. |

The Host wire row computes `folder` from the task thread's current working folder and suppresses it when the associated worktree has gone. The Host emits `worktree` as the `branch`/top-level `path` pair only while that worktree remains available; it does not include the thread's nested `cwd` or private worktree bookkeeping. It always writes `endedAt` from the task's optional end time. These are read-only roster facts, not instructions to open or access a local path.

## Ordering and limits

The native projection preserves Host `work[]` order and continues to project only its first 200 rows. `workTruncated` remains `true` exactly when the Host row list contains more than 200 tasks. Added fields do not reorder, filter or merge tasks. The existing 16 KiB per-Bot projection fallback and 2 MiB poll budget remain unchanged; if either truncation removes a Bot/work projection, consumers must not treat the absent data as a complete roster.

`endedAt` is required by the official activity sort: `lastActive` chooses `endedAt ?? startedAt ?? createdAt`; the existing status ranking and stable row/group order remain client-side. Folder grouping uses `ownFolder` first, then an ordinary `folder` outside that Bot's `cwd`; a task with a worktree remains paired and is not converted into an ordinary-folder group. Worktree presentation uses its branch/path pair. `source.id` keeps its existing projection and is not changed by this extension. `computerOf` is supplied by the outer roster/computer context, not by a task row, and is deliberately not added here.

## Official mapping

The mapping follows the official source:

- `official-electron/host/src/hub/sync.rs` attaches `chat::work::wire` as each Bot's `work` array.
- `official-electron/host/src/chat/work/tasks.rs::row` emits `endedAt`, derives `folder`, marks `ownFolder` only for the plain thread's own folder, and emits an available worktree pair.
- `official-electron/host/src/chat/work/worktree.rs::Worktree::wire` returns `{branch,path}` only while the worktree is still there.
- `official-electron/apps/desktop/src/shared/work.ts::WorkTask` defines these public types; `normalizeWork`, `wherePath`, `threadSections`, and `lastActive` preserve their grouping, path and sort behavior.

The native path remains an explicit read allowlist. It does not add `computerOf`, Bot-level `cwd`, or new `source` fields; it does not modify `BOT_FIELDS`, `schema.rs`, actions, receipts, Session exports, poll generation, or the existing budgets. Invalid or partial new metadata is omitted rather than guessed.

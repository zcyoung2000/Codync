# Agent command projection

This adds one read-only field to the existing local Session poll: `snapshot.bots[].config.agentCommands`. It adds no Session method, Host route, writable Bot field, ACP subscription or command execution capability. The generated `Session.poll(): unknown` declaration is unchanged; consumers decode the JSON contract below.

## Official source

The reference is desktop/Host **2.56.0**, `official-electron` commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`.

- `apps/desktop/src/shared/models.ts:71` declares `Bot.agentCommands`; `:171` defaults an absent list to `[]`; `:237` defines `AgentCommand` as `name: string`, `description: string`, and optional `hint?: string`. This version has no `skill` field.
- `host/crates/agent/src/events.rs:89` decodes ACP `available_commands_update`; `:185` defines its command and `:192` reads `name`, optional `description`, and `input.hint`.
- `host/src/agent/bot/updates.rs:56` accepts command announcements from any session of the Bot's agent, including outside a turn. `host/src/agent/bot/session.rs:444` preserves them during replay filtering. They are not selected-chat history events.
- `host/src/agent/bot/commands.rs:37` trims/normalizes names, keeps each typable name once, and normalizes description/hint. `:54` filters the stored list by the current agent and removes names belonging to built-in commands or the Bot's enabled skills. `:72` replaces the saved `agent.commands.<bot>` list and emits the Bot when it changes.
- `host/src/hub/sync.rs:59` puts that derived list on non-group Bot payloads for the current running agent, including a fallback. `host/src/hub.rs:402` emits the current Bot with its revision.
- `apps/desktop/src/renderer/views/chat/slash-commands.ts:47` consumes the list after built-ins and skills; description falls back to hint. Its `:56` group branch excludes agent commands. `slash-commands.test.ts:30` covers order, hint fallback, running-agent presentation, and group exclusion.

The native source is the already retained Host Bot payload in `BotSummary.config` (`nshm/src/lib.rs::bot_from_value`). Host normalization and current-agent ownership stay authoritative; this projection does not reconstruct them from ACP, infer commands from an agent name, or access a Host during poll.

## JSON field

```ts
type AgentCommand = {
  name: string;
  description: string;
  hint?: string;
};

type BotPollConfig = {
  agentCommands?: AgentCommand[];
};
```

The only output location is `poll().snapshot.bots[index].config.agentCommands`, owned by that same roster row's `id`.

| Source | Projection |
| --- | --- |
| Non-group Bot with no `agentCommands` key, including legacy missing `kind` | `[]`, matching the older-Host compatibility default |
| Explicit empty array | `[]` |
| Array whose every row has string `name` and `description`, and absent or string `hint` | Complete array in Host order, with only those three keys |
| `kind: 'group'`, regardless of a supplied list | Field omitted; a group has no agent command list |
| Non-array value, including explicit `null`, or any invalid row/required field/optional hint type | Entire field omitted; no valid prefix or filtered subset |

Unknown row keys are discarded. Strings, including Unicode, whitespace and an explicitly empty hint, are copied exactly. Names are not trimmed, sorted, deduplicated or inferred in native. A missing description is invalid here: the authoritative Host output supplies a string, including its empty-string default.

## Budgets and absence

The official source defines no independent command count or field-length cap. This projection adds none. The existing serialized **16 KiB per Bot row**, **200 Bot rows**, and **2 MiB total poll** ceilings remain unchanged. The 200-row limit applies to Bots, not to the commands inside a delivered Bot.

The array is validated and projected as a whole. If the containing Bot exceeds 16 KiB after serialization, the existing fallback is `{id, name, truncated:true}` with no config or command list. If the total poll exceeds its budget, the existing fallback sets `snapshot.bots` to `null` and `snapshot.truncated.budget` to `true`, retaining receipts. A further receipt-only overflow still returns the existing `projection_budget` error. There is no partial command truncation or new truncation marker.

Consumers must distinguish a delivered `[]` from an omitted field, a truncated Bot stub, a missing Bot outside the 200-row window, a `busy` poll, or `bots:null`. Those omitted states do not prove that the Bot has no commands. Only a fully delivered, decoded array is usable; do not apply `?? []` indiscriminately at the bridge boundary or keep an old list active after invalid data replaces it.

## Identity and lifecycle

The list travels with its exact Bot row inside the existing `sessionId` envelope. Each poll projects the current retained row without merging lists across Bots or keeping a separate command cache. Host owns the current-agent/fallback association and list replacement. The Host does not expose an ACP session epoch in this field; native neither invents one nor treats the bridge `generation` or Runtime history generation as a command-list revision. Existing SSE/roster event ordering is unchanged by this addition.

The TSX consumer must bind its menu to the current Session, selected owner Bot and bridge selection generation, and recheck them before inserting a candidate. A closed/offline Session, selection in progress, group or selected work thread must not borrow another Bot's main-chat command list. Poll is presentation, not authority to execute a command or a successful action receipt; sending still uses the existing identity-bound chat path. Menu cancellation is local UI state and creates no native request to cancel.

`BOT_FIELDS`, action validation, canonical mutation projections, Runtime/Snapshot types, Session exports and Host/Remote APIs are unchanged. The additional whitelist exists only in `bridge/projection.rs::public_config`; it never exposes the raw Bot payload or accepts `agentCommands` in an `updateBot` body. TSX wiring and real Host/UI acceptance are separate work.

## Focused verification

The `agent_commands_projection_tests` module in `nshm/src/bridge/projection.rs` uses only in-memory Bot/Snapshot/Shared values. It starts no Runtime, worker, listener, Host, Remote or UI, and reads no credential store. It covers exact ordered string fields and unknown-key removal, Bot ownership, legacy absence/empty lists, group exclusion, whole-list rejection, mutation rejection, command counts above 200, the exact 16 KiB boundary and stub, the 200-Bot boundary, and poll-budget omission with an Unknown send receipt preserved.

Run the focused native suite with `cargo test --locked --offline -p codync-nshm --lib bridge::projection::` and inspect the patch with `git diff --check`. Passing these tests does not claim real ACP/Host or TSX/UI acceptance.

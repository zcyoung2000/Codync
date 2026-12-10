# History ABA Patch Validation

## Reconstructed comparison source

- The approved dirty-baseline patch is `/Users/Henry/code/Codync/.nsh/parallel-baseline/nsh-rewrite-current-aba-20261206.patch`, SHA256 `d4accb4f5c81109dfebc31d1a160ad95f7422dcd61023f07f81b9bd1d02cca7e`.
- The accompanying manifest declares base commit `e8d854a557babc74d00760ddf9f336c1b9678c96` and 18 dirty-snapshot files.
- `nshm/src/lib.rs` was reconstructed from that base commit plus only its hunk extracted from the approved patch; `patch --fuzz=0` applied cleanly. The reconstructed Git blob is `b31839b5328cb9eef29fdfbe47120314f61c12ca`, matching the source blob in the approved patch header (`b31839b`). This is the comparison source before this task's ABA tests were added.

## Complete historical increment

- `select-bot-history-aba-complete-v2.patch` changes only `nshm/src/lib.rs`: 327 insertions, 4 deletions.
- Its hunk set adds `Snapshot.history_request_generation` and its default, guards history success/failure by Bot ID plus per-Snapshot generation, and adds the ABA history fixture and regressions.
- Included test helpers: `DelayedHistoryRequest`, `delayed_history_fixture`, `history_entry`, `live_message`, `run_aba_history_race`, and `assert_r2_state_preserved`.
- Included regression tests: `stale_failed_aba_history_request_preserves_reselected_bot_state`, `stale_successful_aba_history_request_does_not_merge_old_entries`, and `stale_failed_same_bot_history_request_preserves_newer_state`.
- Offline validation applied the complete patch to a temporary reconstructed baseline. `git apply --check` passed; the patched source matched the worktree byte-for-byte and had Git blob `4bedf32f06d6b0dca6bc7c269b5306cdef8657ec`.
- The patch changes no reference input, API action, or other method.

## Existing test evidence (not rerun)

- Before the generation fix, `cargo test -p codync-nshm aba_history_request -- --nocapture` executed the two ABA regressions and both failed: the late failure restored the old thread, and the late success merged stale history.
- After the fix, `cargo test -p codync-nshm history_request -- --nocapture` reported `cargo test: 5 passed, 33 filtered out (3 suites, 0.01s)`. This includes the two ABA regressions and same-Bot late-failure regression.
- These compact results are recorded in the preceding Codync tool-result transcript. No raw test log file is available to export from the command archive, so this file records the observed summaries and does not represent itself as a raw log.
- The earlier zero-match filter `stale_aba_history_request` is not counted as a test result.
- `git diff --check` passed after implementation. The complete increment's offline apply check and byte comparison passed during this delivery-integrity correction.

## Remaining boundary

A new thread/response update that does not trigger a new Bot selection does not increment this selection generation; such an update can still race with an older history response. This patch does not modify thread/response update entry points.

# Codync NSH migration workspace

This repository contains the independent NSH desktop implementation and its Rust Host adapter. The official Electron checkout under `official-electron/` is a read-only reference snapshot and remains a separate repository.

- `nsh-client/`: NSH-native Codync desktop app.
- `nshm/`: Rust adapter for the official `codync-host` HTTP/SSE wire protocol.
- `docs/nsh-migration-plan.md`: migration phases, acceptance criteria, and current validation record.
- `docs/nsh-migration-inventory.md`: file-level official Electron migration inventory.
- `tools/count_official_desktop_loc.py`: repeatable line-count report for the pinned Electron desktop source snapshot.

The current app is an early, tested implementation slice—not a parity-complete replacement. Keep every not-yet-migrated Electron capability open in the plan and inventory.

## Build and verify (macOS)

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd nsh-client
~/.local/bin/nsh --version
~/.local/bin/nsh check
~/.local/bin/nsh test
~/.local/bin/nsh package --target macos --out .nsh/out
```

The packaged app is `nsh-client/.nsh/out/Codync NSH.app`. NSH is the supported build/package tool; cargo commands provide the Rust workspace checks. Never run QA against or stop a user's production Host—use a separate loopback port and temporary `CODYNC_HOME` for Host integration tests.

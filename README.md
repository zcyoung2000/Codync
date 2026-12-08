# Codync NSH migration workspace

This repository contains the independent NSH desktop implementation and its Rust Host adapter. The current rewrite uses a TSX entry in QuickJS, with custom native protocol logic in nshm extensions. The official Electron checkout under `official-electron/` is a read-only reference snapshot and remains a separate repository.

The [TSX integration record](docs/nsh-tsx-status.md) is authoritative for the new implementation's current source coverage, missing bridge capabilities, real validation and frozen verification budgets. Historical Rust UI results are not acceptance evidence for the TSX product.

- `nsh-client/`: NSH-native Codync desktop app.
- `nshm/`: Rust adapter for the official `codync-host` HTTP/SSE wire protocol.
- `docs/nsh-migration-plan.md`: migration phases, acceptance criteria, and current validation record.
- `docs/nsh-migration-inventory.md`: file-level official Electron migration inventory.
- `tools/count_official_desktop_loc.py`: repeatable line-count report for the pinned Electron desktop source snapshot.

The current app is an implementation in progress. Keep every not-yet-migrated Electron capability open in the plan and inventory. The old Rust UI package, its compatibility tests and dedicated QA drivers have been removed; its unchanged source remains recoverable from Git. See the [cleanup record](docs/nsh-tsx-cleanup-20261207.md).

## Run and verification status (macOS)

```sh
cd nsh-client
~/.local/bin/nsh --version
~/.local/bin/nsh run
```

The pinned toolchain is NSH 0.8.0. UI hot reload and packaging use NSH; the root Cargo workspace contains only required native/runtime crates. Current tests live under nsh-client/tests. The unified check, original mixed test batch and native Remote directions have reached their recorded stop conditions; cleaning does not authorize another equivalent run. Read the integration ledger before selecting verification. No current final package is accepted. Never run QA against or stop a user's production Host—use an authorized separate loopback port and temporary CODYNC_HOME for Host integration tests.

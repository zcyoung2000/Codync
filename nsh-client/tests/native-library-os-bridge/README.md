# Library OS bridge fixture

This is a deterministic NSH fixture app for the native Library artifact and Bot-file save/open seams. It uses only a synthetic loopback Host; it does not start `codync-host`, Remote, or contact an account. `tools/nsh-library-os-fixture-host.py` creates the Host on an ephemeral `127.0.0.1` port, writes a random dummy bearer token and configured application state under one mode-0700 run directory, copies the fixture project into that directory, and installs an explicit synthetic `CODYNC_HOST_BIN` sentinel. If NSH tries to start any Host binary, the sentinel records the attempt and the run fails. The native extension is read from this isolated worktree; generated fixture project and build state stay in the run directory.

The launcher passes a clean environment, sets `CARGO_NET_OFFLINE=true`, denies child writes to the real user home/repository, and wraps the NSH child in macOS `sandbox-exec`. The profile permits outbound access only to the fixture's exact loopback port. Because the macOS policy names `localhost` rather than a numeric address, the fixture reserves that same port on `::1` with an inert guard socket as well as serving HTTP on `127.0.0.1`. Tests probe the authenticated fixture HTTP route and SHA while another local port, a reserved non-loopback address, synthetic Keychain files, and a synthetic production-token path are denied. It also denies `securityd` Mach lookup and known credential paths. The profile does not claim to block arbitrary writes outside the home/repository or every credential mechanism, and it cannot contain a system app launched by `open_path`; the disposable VM is mandatory for OS acceptance. `sandbox-exec` is deprecated by Apple.

## Build and protocol/UI checks

Run from the isolated Git worktree on macOS. Put the run directory in the system temporary directory, outside the user home and repository; the launcher rejects paths inside either:

```sh
cd "$(git rev-parse --show-toplevel)"
python3 tools/nsh-library-os-fixture-host-test.py
RUN="${TMPDIR:-/private/tmp}/nsh-library-os-fixture-build-$(uuidgen)"
python3 tools/nsh-library-os-fixture-host.py run --mode build --run-dir "$RUN" --nsh "$HOME/.nsh/bin/nsh"
```

The build command runs `nsh build App.tsx` offline and under the same sandbox. The protocol/UI test modes are `read`, `corrupt-artifact`, and `corrupt-file`; for example:

```sh
RUN="${TMPDIR:-/private/tmp}/nsh-library-os-fixture-read-$(uuidgen)"
python3 tools/nsh-library-os-fixture-host.py run --mode read --run-dir "$RUN" --nsh "$HOME/.nsh/bin/nsh"
```

The read test runs `nsh test Read.test.tsx --junit <run-dir>/junit.xml`. It connects to the synthetic event/API routes, verifies the self-contained HTML and full SHA, reads a multi-chunk file and a zero-byte file, and closes the Session. Corruption modes preserve advertised metadata while changing bytes and assert that native integrity checks reject the result.

This worktree currently lacks the ignored source snapshot `official-electron/host/src/remote/crypto.rs`, which `nshm/src/remote/mod.rs:23` includes. The launcher fails closed before starting the fixture when that source is absent; it never invents or copies a substitute. A build was attempted once under the sandbox and stopped at that missing source, with zero fixture requests and no Host launch. Restore the required local source snapshot before retrying the UI build/read tests.

## OS acceptance (disposable VM only)

Do not use `--mode os` on the host. Before running it, use a disposable macOS VM with networking disabled outside the guest, no production credentials, no shared folders or clipboard, and no handoff to a host browser. The attestation is an operator declaration, not an isolation mechanism. The native `open_path` operation can launch the guest's default app outside the NSH process sandbox; therefore a host-side `sandbox-exec` profile alone is insufficient for this phase.

Inside that VM, build a mode-0600 JSON attestation outside the not-yet-created run directory:

```json
{
  "disposableMacOS": true,
  "networkDisconnected": true,
  "noProductionCredentials": true,
  "noSharedFolders": true,
  "noSharedClipboard": true,
  "noHostBrowserHandoff": true,
  "evidence": "identify the disposable VM snapshot and its disabled-network configuration"
}
```

Then run:

```sh
cd "$(git rev-parse --show-toplevel)"
RUN="${TMPDIR:-/private/tmp}/nsh-library-os-fixture-os-$(uuidgen)"
python3 tools/nsh-library-os-fixture-host.py run --mode os --run-dir "$RUN" --nsh "$HOME/.nsh/bin/nsh" --isolation-attestation /path/to/attestation.json
```

In the fixture window, press **Connect fixture**, then verify the read button. Save the artifact, multi-chunk Bot file, and empty Bot file to `$RUN/out` using names `fixture-artifact.html`, `fixture-bot-file.txt`, and `fixture-empty.txt`. For picker cancellation, start a save, enter `cancelled.txt` in the picker without committing, press **Cancel active request**, then dismiss the picker manually if it remains open; confirm no destination or `.partial` file was created. To test cancellation during the read stage before a picker appears, use a separate run with `--read-delay-ms 1000`, press cancel while the UI reports `PENDING`, and confirm no picker or output appears. Repeat a save to an existing destination to inspect the platform overwrite prompt and replacement behavior. Open the artifact and confirm the guest's default application displays the `CODYNC-OS-FIXTURE-v1` marker. A lost native receipt is unconfirmed: inspect the destination and do not retry automatically.

After the UI exits, verify complete bytes and SHA-256 without trusting the UI receipt:

```sh
python3 tools/nsh-library-os-fixture-host.py verify --run-dir "$RUN" \
  --artifact fixture-artifact.html --bot-file fixture-bot-file.txt --empty fixture-empty.txt \
  --absent cancelled.txt
```

The run directory retains `manifest.json`, `requests.jsonl`, `result.json`, `nsh.log`, expected bytes, and selected outputs with private directory permissions. Preserve/copy any evidence needed for review, then remove only that fixture run with:

```sh
python3 tools/nsh-library-os-fixture-host.py cleanup --run-dir "$RUN"
```

The cleanup command accepts only a direct, marked child of the system temporary directory whose name starts with `nsh-library-os-fixture-`. OS picker, overwrite, cancellation, default-app behavior, and VM network isolation remain manual/unverified until such a VM is available.

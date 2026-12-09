#!/usr/bin/env python3
"""Finite local protocol tests; never start NSH, the official Host, or system UI."""

import base64
import hashlib
import http.client
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("os_fixture", Path(__file__).with_name("nsh-library-os-fixture-host.py"))
fixture = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fixture)


class FixtureTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="nsh-fixture-test-")
        self.root = Path(self.directory.name) / "run"
        self.server = fixture.FixtureServer(self.root).start()

    def tearDown(self):
        self.server.close()
        self.directory.cleanup()

    def request(self, route, body=None, token=True, headers=None, method=None, raw=None):
        client = http.client.HTTPConnection("127.0.0.1", self.server.server_port, timeout=3)
        sent = {"Content-Type": "application/json"}
        if token:
            sent["Authorization"] = "Bearer " + self.server.token
        sent.update(headers or {})
        content = raw if raw is not None else fixture.encoded_json(body) if body is not None else None
        client.request(method or ("POST" if body is not None or raw is not None else "GET"), route, content, sent)
        response = client.getresponse()
        status = response.status
        value = json.loads(response.read())
        client.close()
        return status, value

    def test_ephemeral_loopback_token_and_files_are_isolated(self):
        self.assertEqual(self.server.server_address[0], "127.0.0.1")
        self.assertGreater(self.server.server_port, 0)
        env = self.server.runtime_environment()
        self.assertEqual(env["CODYNC_URL"], self.server.url)
        self.assertTrue(Path(env["CODYNC_HOST_BIN"]).is_file())
        self.assertFalse(Path(env["CODYNC_HOST_SENTINEL_RECORD"]).exists())
        self.assertTrue(all(str(self.server.run_dir) in env[key] for key in ("HOME", "CODYNC_HOME", "TMPDIR", "CODYNC_TOKEN_FILE")))
        self.assertEqual((self.root / "token").read_text(), self.server.token)
        self.assertEqual((self.root / "token").stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.request("/health", token=False)[1]["version"], "CODYNC-OS-FIXTURE-v1")

    def test_project_copy_rewrites_native_dependency_without_copying_build_state(self):
        project = fixture.prepare_project(self.server)
        manifest = json.loads((project / "nsh.json").read_text())
        lock = json.loads((project / "nsh.lock").read_text())
        native_path = project / manifest["dependencies"]["codync-native"]["path"]
        self.assertEqual(native_path.resolve(), fixture.NATIVE_EXT.resolve())
        self.assertEqual(lock["packages"][0]["path"], manifest["dependencies"]["codync-native"]["path"])
        self.assertTrue((project / "App.tsx").is_file())
        self.assertTrue((project / "Read.test.tsx").is_file())
        self.assertFalse((project / ".nsh").exists())

    def test_missing_ignored_native_source_fails_build_preflight_closed(self):
        source = fixture.ROOT / "official-electron/host/src/remote/crypto.rs"
        if source.is_file():
            self.assertEqual(fixture.require_native_source(), source)
        else:
            with self.assertRaisesRegex(RuntimeError, "no substitute is synthesized"):
                fixture.require_native_source()

    def test_run_directory_must_be_new_and_outside_home_and_repository(self):
        with self.assertRaisesRegex(ValueError, "outside the real user home"):
            fixture.validate_run_dir(Path.home() / "nsh-library-os-fixture-forbidden")
        with self.assertRaisesRegex(ValueError, "outside the real user home"):
            fixture.validate_run_dir(fixture.ROOT / ".nsh/os-fixture-evidence/nsh-library-os-fixture-forbidden")
        with self.assertRaisesRegex(ValueError, "new, non-symlink"):
            fixture.validate_run_dir(self.server.run_dir)
        outside_temp = Path(tempfile.gettempdir()).parent / "nsh-library-os-fixture-forbidden"
        with self.assertRaisesRegex(ValueError, "direct child of the system temporary directory"):
            fixture.validate_run_dir(outside_temp)

    def test_production_token_cannot_be_inherited(self):
        tool_home = Path(self.directory.name) / "fake-tool-home"
        tool_home.mkdir()
        with patch.dict(os.environ, {"CODYNC_TOKEN": "must-not-be-copied", "OPENAI_API_KEY": "must-not-be-copied", "SSH_AUTH_SOCK": "must-not-be-copied"}):
            environment = fixture.isolated_environment(self.server, tool_home)
        for key in ("CODYNC_TOKEN", "OPENAI_API_KEY", "SSH_AUTH_SOCK", "CODYNC_CLOUD_URL"):
            self.assertNotIn(key, environment)
        self.assertEqual(environment["CARGO_NET_OFFLINE"], "true")
        self.assertEqual(environment["HTTPS_PROXY"], "http://127.0.0.1:9")
        self.assertTrue(Path(environment["CODYNC_HOST_BIN"]).is_file())
        self.assertEqual(Path(environment["CODYNC_HOST_BIN"]).stat().st_mode & 0o777, 0o700)
        self.assertFalse(Path(environment["CODYNC_HOST_SENTINEL_RECORD"]).exists())

    def test_auth_origin_authority_and_unknown_routes_fail_closed(self):
        for route, body in [("/api/hello", {}), ("/api/library", {"botId": self.server.dataset.spec["botId"]})]:
            self.assertEqual(self.request(route, body, token=False)[0], 401)
            self.assertEqual(self.request(route, body, headers={"Authorization": "Bearer wrong"})[0], 401)
            self.assertEqual(self.request(route, body, headers={"Origin": "https://example.invalid"})[0], 403)
            self.assertEqual(self.request(route, body, headers={"Host": "localhost"})[0], 403)
        self.assertEqual(self.request("/api/createBot", {"name": "must-not-mutate"})[0], 404)
        self.assertEqual(self.request("/api/hello?redirect=1", {})[0], 404)
        self.assertEqual(self.request("http://example.invalid/", {})[0], 403)
        self.assertEqual(self.request("/health", method="DELETE")[0], 501)

    def test_exact_schema_and_bounded_json_are_required(self):
        self.assertEqual(self.request("/api/hello", {"unexpected": True})[0], 400)
        self.assertEqual(self.request("/api/hello", raw=b"{")[0], 400)
        self.assertEqual(self.request("/api/hello", raw=b'{"a":1,"a":2}')[0], 400)
        self.assertEqual(self.request("/api/hello", raw=b" " * (fixture.REQUEST_LIMIT + 1))[0], 413)
        self.assertEqual(self.request("/api/hello", {})[0], 200)

    def test_history_is_empty_and_only_fixture_bots_are_accepted(self):
        owner = self.server.dataset.spec["botId"]
        self.assertEqual(self.request("/api/history", {"botId": owner, "limit": 200, "beforeSeq": 2**63 - 1}),
                         (200, {"entries": [], "hasMore": False}))
        self.assertEqual(self.request("/api/history", {"botId": "production", "limit": 200, "beforeSeq": 3})[0], 400)
        self.assertEqual(self.request("/api/library", {"botId": "production"})[0], 400)
        self.assertEqual(self.request("/api/library", {"botId": owner})[1], self.server.dataset.catalog())

    def test_artifact_is_self_contained_and_sha_verified(self):
        artifact = self.server.dataset.artifact
        status, reply = self.request("/api/readArtifact", {"botId": artifact["botId"], "artifactId": artifact["id"], "offset": 0})
        self.assertEqual(status, 200)
        content = base64.b64decode(reply["data"], validate=True)
        self.assertEqual(reply["artifact"], artifact)
        self.assertEqual(len(content), artifact["size"])
        self.assertEqual(hashlib.sha256(content).hexdigest(), artifact["sha256"])
        self.assertNotIn(b"<script", content)
        self.assertNotIn(b"https://", content)

    def test_file_multichunk_and_empty_file_have_exact_size_and_sha(self):
        for entry, metadata, expected in self.server.dataset.files.values():
            content = b""
            offsets = list(range(0, len(expected), fixture.CHUNK)) or [0]
            for offset in offsets:
                status, reply = self.request("/api/readFile", {"entryId": entry, "fileId": metadata["id"], "offset": offset})
                self.assertEqual(status, 200)
                self.assertEqual(reply["size"], len(expected))
                chunk = base64.b64decode(reply["data"], validate=True)
                self.assertEqual(len(chunk), min(fixture.CHUNK, len(expected) - offset))
                content += chunk
            self.assertEqual(content, expected)
            self.assertEqual(hashlib.sha256(content).hexdigest(), metadata["sha256"])
        self.assertGreater(len(self.server.dataset.file), fixture.CHUNK)

    def test_file_requires_exact_entry_file_and_aligned_offset(self):
        entry, metadata, content = next(iter(self.server.dataset.files.values()))
        body = {"entryId": entry, "fileId": metadata["id"], "offset": 0}
        for change in ({"entryId": "foreign"}, {"fileId": "foreign"}, {"offset": True}, {"offset": 1},
                       {"offset": -1}, {"offset": len(content)}, {"offset": fixture.CHUNK * 2}):
            self.assertEqual(self.request("/api/readFile", {**body, **change})[0], 400)
        self.assertEqual(self.request("/api/readFile", {**body, "botId": "extra"})[0], 400)

    def test_fault_mode_changes_bytes_without_changing_metadata(self):
        self.server.fault = "corrupt-artifact"
        artifact = self.server.dataset.artifact
        _, reply = self.request("/api/readArtifact", {"botId": artifact["botId"], "artifactId": artifact["id"], "offset": 0})
        self.assertEqual(reply["artifact"], artifact)
        self.assertNotEqual(hashlib.sha256(base64.b64decode(reply["data"])).hexdigest(), artifact["sha256"])

    def test_sse_supplies_only_fixture_roster_and_stops_on_shutdown(self):
        client = http.client.HTTPConnection("127.0.0.1", self.server.server_port, timeout=3)
        client.request("GET", "/events?since=0&client=desktop", headers={"Authorization": "Bearer " + self.server.token})
        reply = client.getresponse()
        self.assertEqual(reply.status, 200)
        events = []
        for _index in range(3):
            events.append(json.loads(reply.readline().removeprefix(b"data: ")))
            self.assertEqual(reply.readline(), b"\n")
        self.assertEqual(events, self.server.dataset.events())
        self.server.stopping.set()
        self.assertEqual(reply.read(), b"")
        client.close()

    def test_audit_never_records_token_or_untrusted_query(self):
        self.request("/api/hello", {})
        self.request("/unknown?secret=must-not-log", {})
        log = self.server.audit_path.read_text()
        self.assertNotIn(self.server.token, log)
        self.assertNotIn("must-not-log", log)
        self.assertIn('"authenticated":true', log)

    def test_output_verification_detects_full_hash_empty_and_partial(self):
        output = self.root / "out"
        for name, expected in self.server.manifest["expected"].items():
            (output / name).write_bytes((self.root / "expected" / name).read_bytes())
        report = fixture.verify_outputs(self.root, "fixture-artifact.html", "fixture-bot-file.txt", "fixture-empty.txt", ["cancelled.txt"])
        self.assertEqual(len(report["verified"]), 3)
        (output / "fixture-bot-file.txt").write_text("truncated")
        with self.assertRaises(ValueError):
            fixture.verify_outputs(self.root, None, "fixture-bot-file.txt", None, [])
        (output / ".unfinished.partial").touch()
        with self.assertRaises(ValueError):
            fixture.verify_outputs(self.root, None, None, None, [])
        with self.assertRaises(ValueError):
            fixture.verify_outputs(self.root, "../token", None, None, [])

    def test_os_mode_requires_explicit_isolation_record(self):
        with self.assertRaises(ValueError):
            fixture.attest(None)
        record = self.root / "attestation.json"
        record.write_text('{}')
        with self.assertRaises(ValueError):
            fixture.attest(record)

    @unittest.skipUnless(sys.platform == "darwin" and Path("/usr/bin/sandbox-exec").is_file(), "macOS sandbox probe")
    def test_sandbox_allows_only_fixture_port_and_denies_credentials(self):
        tool_home = Path(self.directory.name) / "fake-tool-home"
        secret_directory = tool_home / "Library/Keychains"
        secret_directory.mkdir(parents=True)
        fake_secret = secret_directory / "fixture-only.txt"
        fake_secret.write_text("dummy-data-never-production")
        codync_directory = tool_home / ".codync"
        codync_directory.mkdir()
        fake_token = codync_directory / "token"
        fake_token.write_text("dummy-token-never-production")
        blocked_write = tool_home / "blocked-write"
        allowed_write = self.server.run_dir / "tmp/policy-write-probe"
        trap = socket.socket()
        trap.bind(("127.0.0.1", 0))
        trap.listen(1)
        probe = """import base64, errno, hashlib, http.client, json, socket, sys
from pathlib import Path
with socket.socket() as local:
    local.connect(('127.0.0.1', int(sys.argv[1])))
if socket.has_ipv6:
    with socket.socket(socket.AF_INET6) as local_guard:
        local_guard.connect(('::1', int(sys.argv[1])))
with socket.socket() as other_local:
    other_local.settimeout(1)
    result = other_local.connect_ex(('127.0.0.1', int(sys.argv[2])))
    assert result in (errno.EPERM, errno.EACCES), result
with socket.socket() as external:
    external.settimeout(1)
    result = external.connect_ex(('192.0.2.1', 9))
    assert result in (errno.EPERM, errno.EACCES), result
port, token = int(sys.argv[1]), sys.argv[3]
def request(route, body=None, auth=True):
    client = http.client.HTTPConnection('127.0.0.1', port, timeout=2)
    headers = {'Content-Type': 'application/json'}
    if auth:
        headers['Authorization'] = 'Bearer ' + token
    payload = None if body is None else json.dumps(body).encode()
    client.request('GET' if body is None else 'POST', route, payload, headers)
    response = client.getresponse()
    value = json.loads(response.read())
    client.close()
    return response.status, value
assert request('/health', auth=False)[0] == 200
status, artifact = request('/api/readArtifact', {'botId': 'os-fixture-bot',
    'artifactId': '6c123a40-d907-4bd9-ae65-6ad5c835085a', 'offset': 0})
content = base64.b64decode(artifact['data'], validate=True)
assert status == 200 and hashlib.sha256(content).hexdigest() == artifact['artifact']['sha256']
assert request('/api/createBot', {'name': 'forbidden'})[0] == 404
assert request('/api/library', {'botId': 'os-fixture-bot'}, auth=False)[0] == 401
for path in sys.argv[4:6]:
    try:
        Path(path).read_bytes()
    except PermissionError:
        pass
    else:
        raise AssertionError('synthetic credential path was readable: ' + path)
try:
    Path(sys.argv[6]).write_text('forbidden')
except PermissionError:
    pass
else:
    raise AssertionError('write into synthetic user home was allowed')
Path(sys.argv[7]).write_text('fixture-only')
print('fixture API/SHA and run-dir writes allowed; other ports and synthetic credentials/home denied')
"""
        try:
            command = fixture.sandbox_command(self.server,
                [sys.executable, "-c", probe, str(self.server.server_port), str(trap.getsockname()[1]),
                 self.server.token, str(fake_secret.resolve()), str(fake_token.resolve()),
                 str(blocked_write), str(allowed_write)], tool_home)
            result = subprocess.run(command, capture_output=True, text=True, timeout=5,
                                    env={"PATH": "/usr/bin:/bin", "HOME": str(tool_home)})
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn("fixture API/SHA and run-dir writes allowed; other ports and synthetic credentials/home denied", result.stdout)
            self.assertFalse(blocked_write.exists())
            self.assertEqual(allowed_write.read_text(), "fixture-only")
        finally:
            trap.close()

    def test_host_start_sentinel_is_synthetic_and_records_attempts(self):
        environment = self.server.runtime_environment()
        sentinel = Path(environment["CODYNC_HOST_BIN"])
        result = subprocess.run([str(sentinel)], env=environment, check=False)
        self.assertEqual(result.returncode, 78)
        self.assertEqual(Path(environment["CODYNC_HOST_SENTINEL_RECORD"]).read_text().strip(), "attempted")
        self.assertNotIn("codync-host", sentinel.name)

    def test_shutdown_releases_port_and_does_not_remove_evidence(self):
        port = self.server.server_port
        self.server.close()
        self.server.thread = None
        with socket.socket() as client:
            self.assertNotEqual(client.connect_ex(("127.0.0.1", port)), 0)
        self.assertTrue((self.root / "manifest.json").is_file())
        self.assertFalse((self.root / "host-launch-attempted").exists())

    def test_cleanup_requires_stopped_marked_temp_child(self):
        run_dir = Path(tempfile.gettempdir()) / ("nsh-library-os-fixture-cleanup-" + os.urandom(8).hex())
        server = fixture.FixtureServer(run_dir)
        with self.assertRaisesRegex(ValueError, "still active"):
            fixture.cleanup_run(run_dir)
        server.close()
        fixture.cleanup_run(run_dir)
        self.assertFalse(run_dir.exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)

import { expect, test } from "nsh/test";
import { canCreate, canDeleteSnapshots, profileInput, safeWebUrl, sshDraft, validCallback } from "../../src/features/remote/model";
import { permitted } from "../../src/features/remote/policy";
import { overview } from "./fixtures";

test("SSH validation matches official host, user, port and absolute path argument boundaries", () => {
  const draft = { ...sshDraft(null, 19222), host: "host_alias" };
  expect(profileInput(draft).profile).toEqual({ host: "host_alias", name: "", user: null, port: null, remotePort: 19222, identityFile: null });
  for (const host of ["-oProxyCommand=bad", "user@host", "host;command", "host with spaces"]) expect(profileInput({ ...draft, host }).profile).toBe(null);
  for (const port of ["0", "65536", "22.5", "2e2", "22;echo"]) expect(profileInput({ ...draft, port }).profile).toBe(null);
  expect(profileInput({ ...draft, identityFile: "~/.ssh/key" }).profile).toBe(null);
  expect(profileInput({ ...draft, identityFile: "/fixture/key" }).profile?.identityFile).toBe("/fixture/key");
});

test("cloud creation honors capability, account, loaded state, provider key and server quota", () => {
  const view = overview(); const provider = view.cloud.providers[0];
  expect(canCreate(view, provider)).toBe(true);
  provider.credential!.blocking = true; expect(canCreate(view, provider)).toBe(false);
  provider.credential!.blocking = false; provider.credential!.problem = "Plan problem"; expect(canCreate(view, provider)).toBe(true);
  view.cloud.limit = 1; expect(canCreate(view, provider)).toBe(false);
  expect(canDeleteSnapshots({ ...view.cloud.machines[0], snapshots: false })).toBe(false);
  expect(canDeleteSnapshots({ ...view.cloud.machines[0], computerId: null })).toBe(false);
});

test("SSH trust, installation and account decisions follow observed state instead of Host online globally", () => {
  const view = overview(); view.managed[0].online = false;
  expect(permitted(view, "sshTrustHostKey", { profileId: "ssh-1", revision: "ssh-r1", challenge: "challenge-1", fingerprints: ["SHA256:fixture-fingerprint"] })).toBe(true);
  view.ssh.status["ssh-1"] = { kind: "notInstalled", shell: "powershell" };
  expect(permitted(view, "sshInstall", { profileId: "ssh-1", revision: "ssh-r1" })).toBe(false);
  expect(permitted(view, "cloudRemoveKey", { provider: "fixture-provider" })).toBe(false);
  expect(permitted(view, "revokeDevice", { computerId: "fixture-mac", revision: "mac-1", key: "fixture-device-public-key" })).toBe(false);
});

test("ordinary pairing approval does not invent a join-account choice", () => {
  const view = overview(); const request = view.managed[0].pairingRequests[0];
  request.canJoin = false; request.phoneOnly = false;
  const target = { computerId: "fixture-mac", revision: "mac-1", requestId: "pair-1", requestRevision: "pair-r1" };
  expect(permitted(view, "decidePairing", { ...target, decision: "approve" })).toBe(true);
  expect(permitted(view, "decidePairing", { ...target, decision: "joinAccount" })).toBe(false);
});

test("system opening accepts HTTPS only and callbacks reject changed authority, path and duplicated nonce", () => {
  expect(safeWebUrl("https://provider.example.invalid/keys")).toBe(true);
  for (const url of ["file:///tmp/key", "javascript:run()", "https://user@provider.example.invalid", "https://host\\evil"]) expect(safeWebUrl(url)).toBe(false);
  expect(validCallback("codync-nsh://callback?rotating_token_nonce=fixture", "codync-nsh")).toBe(true);
  for (const callback of ["codync-nsh://callback.evil?rotating_token_nonce=fixture", "codync-nsh://callback/path", "codync-nsh://callback?rotating_token_nonce=a&rotating_token_nonce=b", "codync://callback?rotating_token_nonce=fixture"]) expect(validCallback(callback, "codync-nsh")).toBe(false);
});

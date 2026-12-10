import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { spawnSync } from "node:child_process";

const root = resolve(import.meta.dirname, "../..");
const handoff = join(root, "docs/nsh-tsx-remote");
const requiredRoot = name => {
  const value = process.env[name];
  if (!value) throw new Error(`Set ${name} to the corresponding source checkout`);
  return resolve(value);
};
const integration = requiredRoot("NSH_REMOTE_INTEGRATION_ROOT");
const official = requiredRoot("NSH_REMOTE_OFFICIAL_ROOT");
const nsh = process.env.NSH_REMOTE_OFFICIAL_NSH_ROOT
  ? resolve(process.env.NSH_REMOTE_OFFICIAL_NSH_ROOT)
  : join(integration, ".nsh/official-nsh-0.8.0");
const digest = bytes => createHash("sha256").update(bytes).digest("hex");
const run = (args, cwd = root) => {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.status !== 0) throw new Error(`Packaging git operation failed: ${args[0]} (${result.status}) ${result.stderr}`);
  return result.stdout.trim();
};
const shared = ["nsh-client/src/features/contracts.ts", "nsh-client/tsconfig.json",
  ...["Button", "Content", "Dialog", "Field", "Select", "Switch", "Tabs", "Icon"].map(name => `nsh-client/src/ui/${name}.tsx`)];
const references = [
  ...shared.map(path => ({ origin: "integration", root: integration, path, snapshot: `inputs/${path}` })),
  ...["docs/nsh-tsx-architecture.md", "docs/nsh-tsx-feature-contract.md", "nsh-client/src/app/store.ts",
    "nsh-client/src/features/settings/ComputersPage.tsx", "nsh-client/src/features/settings/NetworkPage.tsx"].map(path => ({ origin: "integration", root: integration, path })),
  ...["skills/nsh/references/mixed.md", "website/docs/reactivity.md", "website/docs/forms-and-keyboard.md", "website/docs/testing-and-trace.md",
    "website/modules/nsh.md", "website/elements/list.md", "website/elements/scroll.md"].map(path => ({ origin: "official-nsh-v0.8.0", root: nsh, path })),
  ...["apps/desktop/src/shared/ssh.ts", "apps/desktop/src/preload/ssh.ts", "apps/desktop/src/main/ssh.ts", "apps/desktop/src/main/ssh-profile.ts",
    "apps/desktop/src/main/account.ts", "apps/desktop/src/main/cloud.ts", "apps/desktop/src/renderer/store/account.ts", "apps/desktop/src/renderer/store/cloud.ts",
    "apps/desktop/src/renderer/store/cloud-computer.ts", "apps/desktop/src/renderer/lib/cloud-computer.ts", "apps/desktop/src/renderer/lib/account-copy.ts",
    "apps/desktop/src/renderer/views/settings/ComputersView.tsx", "apps/desktop/src/renderer/views/settings/SSHRow.tsx", "apps/desktop/src/renderer/views/settings/SSHConfigSuggestions.tsx",
    "apps/desktop/src/renderer/views/settings/CodyncCloudSection.tsx", "apps/desktop/src/renderer/views/settings/CloudKeySheet.tsx", "apps/desktop/src/renderer/views/settings/NewCloudComputerSheet.tsx",
    "apps/desktop/src/renderer/views/settings/AuthorizedDevicesSection.tsx", "apps/desktop/src/renderer/views/settings/RelayFields.tsx", "apps/desktop/src/renderer/views/settings/ApprovalSheet.tsx",
    "apps/desktop/src/renderer/views/PairingCode.tsx", "apps/desktop/src/renderer/views/PairingRequestPrompt.tsx", "apps/desktop/src/renderer/views/DeleteAccountPrompt.tsx",
    "host/src/api/remote.rs", "host/src/remote/short_code.rs", "cloud/src/routes/cloud-computers.ts", "cloud/src/routes/cloud-credentials.ts"].map(path => ({ origin: "official-codync", root: official, path })),
  ...["nshm/src/remote/account.rs", "nshm/src/remote/runtime.rs", "nshm/src/remote/host.rs", "nshm/src/remote/cloud.rs", "nshm/src/remote/lifecycle.rs"].map(path => ({ origin: "task-git-baseline", root, path })),
];
const inputs = references.map(reference => {
  const source = join(reference.root, reference.path);
  const bytes = readFileSync(source);
  if (reference.snapshot) {
    const destination = join(handoff, reference.snapshot);
    mkdirSync(dirname(destination), { recursive: true });
    writeFileSync(destination, bytes);
  }
  return { origin: reference.origin, source: `${reference.origin}:${reference.path}`, path: reference.path, sha256: digest(bytes), bytes: bytes.length,
    ...(reference.snapshot ? { snapshot: reference.snapshot } : {}) };
});
const manifest = {
  capturedAt: new Date().toISOString(),
  taskId: "e7595e06-f6fe-46a4-94c6-d183b26f0e22",
  taskHead: run(["rev-parse", "HEAD"]),
  taskBranch: run(["branch", "--show-current"]),
  integrationHead: run(["rev-parse", "HEAD"], integration),
  officialCodyncHead: run(["rev-parse", "HEAD"], official),
  officialNshCommit: "9a8afffa70042b74600217e0862ae7e364635e61",
  note: "Working-file hashes are authoritative; integration TSX is not in Git HEAD. Snapshots are minimal public source only.",
  files: inputs,
};
writeFileSync(join(handoff, "input-manifest.json"), `${JSON.stringify(manifest, null, 2)}\n`);

const walk = directory => readdirSync(directory, { withFileTypes: true }).flatMap(entry => {
  const path = join(directory, entry.name);
  return entry.isDirectory() ? walk(path) : [relative(root, path)];
});
const files = [
  ...walk(join(root, "nsh-client/src/features/remote")),
  ...walk(join(root, "nsh-client/tests/remote")),
  ...walk(join(handoff, "inputs")),
  "docs/nsh-tsx-remote/.gitignore", "docs/nsh-tsx-remote/HANDOFF.md", "docs/nsh-tsx-remote/package.mjs", "docs/nsh-tsx-remote/input-manifest.json",
].sort();
const chunks = files.map(path => {
  if (run(["ls-files", "--", path])) throw new Error(`Refusing to package a tracked modification as an additive file: ${path}`);
  const result = spawnSync("git", ["diff", "--no-index", "--", "/dev/null", path], { cwd: root, maxBuffer: 16 * 1024 * 1024 });
  if (result.status !== 1 || !result.stdout.length) throw new Error(`Could not generate additive diff for ${path}`);
  return result.stdout;
});
const patch = Buffer.concat(chunks);
const patchHash = digest(patch);
const patchPath = join(handoff, "remote.patch");
writeFileSync(patchPath, patch);
const rebuiltRelative = `docs/nsh-tsx-remote/.reconstruction/${patchHash.slice(0, 16)}`;
const rebuilt = join(root, rebuiltRelative);
if (!existsSync(rebuilt)) run(["apply", `--directory=${rebuiltRelative}`, patchPath]);
const outputs = files.map(path => {
  const original = readFileSync(join(root, path));
  const reconstructed = readFileSync(join(rebuilt, path));
  const expected = digest(original);
  const actual = digest(reconstructed);
  if (expected !== actual) throw new Error(`Offline reconstruction mismatch: ${path}`);
  return { path, bytes: original.length, sha256: expected, reconstructedSha256: actual, equal: true };
});
const receipt = {
  createdAt: new Date().toISOString(), patch: "remote.patch", patchSha256: patchHash, patchBytes: patch.length,
  baseHead: manifest.taskHead, additiveOnly: true, files: outputs,
  reconstructedUnder: rebuilt,
  evidence: "git apply without --index in a task-owned artifact directory; every output SHA-256 equals the source file. No build/check/test/UI/Host execution.",
  applied: true, byteIdentical: true, fileCount: outputs.length,
  sharedInputsInstalledAtLivePaths: false, compileRun: false, testsRun: false, screenshotsReviewed: false,
};
writeFileSync(join(handoff, "reconstruction.json"), `${JSON.stringify(receipt, null, 2)}\n`);
writeFileSync(join(handoff, "SHA256SUMS"), ["remote.patch", "input-manifest.json", "reconstruction.json"].map(name => `${digest(readFileSync(join(handoff, name)))}  ${name}`).join("\n") + "\n");
console.log(JSON.stringify({ patchSha256: patchHash, patchBytes: patch.length, files: outputs.length, inputFiles: inputs.length, reconstruction: "byte-identical", branch: manifest.taskBranch }, null, 2));

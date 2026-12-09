import type { MutationMap, Overview, ReadMap, RemoteResult } from "../../src/features/remote/contract";
import type { RemoteLifecycle, RemoteSessionClient } from "../../src/features/remote/session-contract";

export function overview(): Overview {
  return {
    revision: 1,
    account: { configured: true, ready: true, phase: "signedIn", user: { userId: "fixture-user", email: "fixture@example.invalid" }, attempt: null, callbackScheme: "codync-nsh-fixture", error: null },
    capabilities: { account: true, ssh: true, sshInstall: true, cloud: true },
    managed: [{ id: "fixture-mac", revision: "mac-1", name: "Fixture Mac", online: true, manageable: true, transport: "local",
      cloud: { enabled: true, url: "https://relay.example.invalid", tokenSet: false, connected: true, lastError: null, relay: "codync", approval: "code", assistants: false, owner: { userId: "fixture-user", email: "fixture@example.invalid" }, canJoinAccount: false, joinsAccountOnEnable: false },
      devices: [{ key: "fixture-device-public-key", name: "Fixture Phone", platform: "ios", source: "account", connected: true, lastSeenAt: null }],
      accessRequests: [{ id: "access-1", revision: "access-r1", deviceName: "Asking Phone", platform: "ios", email: "fixture@example.invalid", code: "123456", expiresAt: 4102444800000 }],
      pairingRequests: [{ id: "pair-1", revision: "pair-r1", deviceName: "Pairing Phone", platform: "ios", email: "fixture@example.invalid", code: "654321", expiresAt: 4102444800000, canJoin: true, phoneOnly: true, removes: ["Previous Phone"] }] }],
    ssh: { profiles: [{ id: "ssh-1", revision: "ssh-r1", host: "fixture-linux", port: null, user: null, identityFile: null, remotePort: 19222, computerId: null, name: "Fixture Linux" }],
      status: { "ssh-1": { kind: "confirmHostKey", challenge: "challenge-1", fingerprints: ["SHA256:fixture-fingerprint"], name: "fixture-linux" } }, needsLinger: [], defaultRemotePort: 19222 },
    computers: [{ computerId: "older-mac", revision: "older-r1", name: "Earlier Mac", online: false, olderCopy: true, cloud: null }],
    cloud: { loaded: true, available: true, limit: 2, error: null,
      providers: [{ provider: "fixture-provider", name: "Fixture Provider", region: "Fixture Region", keyPrompt: "fixture_…", plan: "Fixture pricing only", setup: { page: "https://provider.example.invalid/keys", steps: ["Create a provider key"], commands: "" }, credential: { hint: "fixture_…1234", problem: null } }],
      machines: [{ cloudComputerId: "machine-1", revision: "machine-r1", provider: "fixture-provider", providerName: "Fixture Provider", region: "Fixture Region", name: "Fixture Cloud", computerId: "cloud-host-1", state: "stopped", snapshots: true, backupAt: null }] },
    errors: { account: null, managed: null, ssh: null, computers: null },
  };
}

export function deferred<Value>() {
  let resolve!: (value: Value) => void;
  const promise = new Promise<Value>(accept => { resolve = accept; });
  return { promise, resolve };
}

export class FixtureClient implements RemoteSessionClient {
  scopeValue: string | null = "scope-1";
  value = overview();
  reads: { method: string; body: unknown }[] = [];
  mutations: { action: string; body: unknown }[] = [];
  reader: ((method: keyof ReadMap, body: unknown) => Promise<unknown>) | null = null;
  mutator: ((action: keyof MutationMap, body: unknown) => Promise<RemoteResult>) | null = null;
  outcome: RemoteResult["outcome"] = "succeeded";
  onMutation: () => void = () => {};
  receipt: RemoteResult = { id: "receipt-1", scope: "scope-1", outcome: "unknown", message: "fixture" };
  lastAction: keyof MutationMap = "cloudRename";
  hasRetainedReceipt = false;
  consumed = new Set<string>();
  acknowledgements: { expectedScope: string; originalScope: string; receiptId: string }[] = [];
  scope() { return this.scopeValue; }
  revision() { return this.value.revision; }
  lifecycle(): RemoteLifecycle {
    const retained = this.hasRetainedReceipt && this.receipt.id ? [{ id: this.receipt.id, scope: this.receipt.scope, action: this.lastAction, outcome: this.receipt.outcome, nextScope: this.receipt.nextScope ?? null, acknowledgement: this.consumed.has(`${this.receipt.scope}:${this.receipt.id}`) ? "consumed" as const : "retained" as const }] : [];
    const locked = this.hasRetainedReceipt && this.receipt.outcome === "unknown";
    return { phase: locked ? "unknownLocked" : "ready", configured: true, active: true, scope: this.scope(), revision: this.revision(), epoch: 1, locked: locked || !this.scope(), error: null, pending: null, receipts: retained };
  }
  sync(): void {}
  consumeReceipt(originalScope: string, receiptId: string): boolean {
    if (!this.hasRetainedReceipt || this.receipt.scope !== originalScope || this.receipt.id !== receiptId
      || !["succeeded", "failed", "notSent"].includes(this.receipt.outcome) || this.consumed.has(`${originalScope}:${receiptId}`)) return false;
    this.consumed.add(`${originalScope}:${receiptId}`);
    return true;
  }
  async acknowledgeReceipt(originalScope: string, receiptId: string): Promise<boolean> {
    if (!this.consumed.has(`${originalScope}:${receiptId}`)) return false;
    const expectedScope = this.scope();
    if (!expectedScope) return false;
    this.acknowledgements.push({ expectedScope, originalScope, receiptId });
    this.consumed.delete(`${originalScope}:${receiptId}`);
    this.receipt = { ...this.receipt, id: "" };
    this.hasRetainedReceipt = false;
    return true;
  }
  stop(): void {}

  async readRemote<Method extends keyof ReadMap>(method: Method, body: ReadMap[Method]["input"]): Promise<{ scope: string; value: ReadMap[Method]["output"] }> {
    this.reads.push({ method, body });
    if (this.reader) return await this.reader(method, body) as { scope: string; value: ReadMap[Method]["output"] };
    let value: unknown = this.value;
    if (method === "sshConfig") value = { access: "ask", hosts: [] };
    if (method === "receipt") value = this.receipt;
    if (method === "joinPreview" || method === "leavePreview") {
      const target = body as ReadMap["joinPreview"]["input"];
      value = { token: "fixture-preview", computerId: target.computerId, computerRevision: target.revision,
        userId: this.value.account.user?.userId ?? null, names: ["Fixture Phone"], namesKnown: true, expiresAt: 4102444800000 };
    }
    return { scope: body.expectedScope, value } as { scope: string; value: ReadMap[Method]["output"] };
  }

  async mutateRemote<Action extends keyof MutationMap>(action: Action, body: MutationMap[Action] & { expectedScope: string }, _label: string): Promise<RemoteResult> {
    this.mutations.push({ action, body });
    this.onMutation();
    this.lastAction = action;
    if (this.mutator) {
      const result = await this.mutator(action, body);
      this.receipt = result;
      this.hasRetainedReceipt = !!result.id && result.outcome !== "notSent";
      return result;
    }
    if (this.outcome === "succeeded" && action === "sshSave") {
      const saved = body as MutationMap["sshSave"];
      this.value.ssh.profiles.push({ ...saved.profile, id: "ssh-new", revision: "ssh-new-r1", computerId: null });
      this.value.ssh.status["ssh-new"] = { kind: "idle" };
      this.value.revision += 1;
    }
    this.receipt = { scope: body.expectedScope, id: "receipt-1", outcome: this.outcome, message: "fixture" };
    this.hasRetainedReceipt = true;
    return this.receipt;
  }
}

import type { Json, MutationResult } from "../contracts";

export type Account = {
  configured: boolean;
  ready: boolean;
  phase: "unconfigured" | "signedOut" | "waitingForBrowser" | "verificationRequired" | "signedIn";
  user: { userId: string; email: string | null } | null;
  attempt: string | null;
  callbackScheme: string | null;
  error: string | null;
};

export type Device = {
  key: string;
  name: string;
  platform: string;
  source: "account" | "qr";
  connected: boolean;
  lastSeenAt: number | null;
};

export type AccessRequest = {
  id: string;
  revision: string;
  deviceName: string;
  platform: string;
  email: string | null;
  code: string | null;
  expiresAt: number;
};

export type PairingRequest = AccessRequest & { canJoin: boolean; phoneOnly: boolean; removes: string[] };

export type ManagedComputer = {
  id: string;
  revision: string;
  name: string;
  online: boolean;
  manageable: boolean;
  transport: "local" | "ssh";
  cloud: null | {
    enabled: boolean;
    url: string | null;
    tokenSet: boolean;
    connected: boolean;
    lastError: string | null;
    relay: "codync" | "private";
    approval: "auto" | "code";
    assistants: boolean | null;
    owner: { userId: string; email: string | null } | null;
    canJoinAccount: boolean;
    joinsAccountOnEnable: boolean;
  };
  devices: Device[];
  accessRequests: AccessRequest[];
  pairingRequests: PairingRequest[];
};

export type SSHProfile = {
  id: string;
  revision: string;
  host: string;
  port: number | null;
  user: string | null;
  identityFile: string | null;
  remotePort: number;
  computerId: string | null;
  name: string;
};

export type SSHStatus = {
  kind: "idle" | "connecting" | "confirmHostKey" | "connected" | "retrying" | "failed" | "notInstalled" | "installing";
  step?: string;
  message?: string;
  detail?: string;
  challenge?: string;
  name?: string;
  fingerprints?: string[];
  shell?: "posix" | "cmd" | "powershell";
  installFailure?: string;
};

export type Provider = {
  provider: string;
  name: string;
  region: string;
  plan?: string;
  keyPrompt: string;
  setup: { page: string; steps?: string[]; commands: string };
  offer?: { label: string; detail: string; url: string };
  credential: { hint: string; problem: string | null; blocking?: boolean } | null;
};

export type CloudMachine = {
  cloudComputerId: string;
  revision: string;
  provider: string;
  providerName: string;
  region: string;
  name: string;
  computerId: string | null;
  state: "starting" | "running" | "stopping" | "stopped" | "failed";
  snapshots?: boolean;
  backupAt: number | null;
};

export type AccountComputer = {
  computerId: string;
  revision: string;
  name: string;
  online: boolean;
  olderCopy: boolean;
  cloud: { providerName: string; region: string; state: CloudMachine["state"] } | null;
};

export type Overview = {
  revision: number;
  account: Account;
  capabilities: { account: boolean; ssh: boolean; sshInstall: boolean; cloud: boolean };
  managed: ManagedComputer[];
  ssh: { profiles: SSHProfile[]; status: Record<string, SSHStatus>; needsLinger: string[]; defaultRemotePort: number };
  computers: AccountComputer[];
  cloud: { loaded: boolean; available: boolean; limit: number; providers: Provider[]; machines: CloudMachine[]; error: string | null };
  errors: { account: string | null; managed: string | null; ssh: string | null; computers: string | null };
};

export type Preview = {
  token: string;
  computerId: string;
  computerRevision: string;
  userId: string | null;
  names: string[];
  namesKnown: boolean;
  expiresAt: number;
};

export type SSHConfig = {
  access: "ask" | "allowed" | "denied";
  hosts: { alias: string; hostname: string | null; user: string | null }[];
};

export type PairingOffer = { computerId: string; pairingUrl: string; shortCode: string | null; expiresAt: number };
export type RemoteResult = MutationResult & { scope: string; nextScope?: string };
type Scoped = { expectedScope: string };
type Target = { computerId: string; revision: string };
type ProfileTarget = { profileId: string; revision: string };
type MachineTarget = { cloudComputerId: string; revision: string };

export type ReadMap = {
  overview: { input: Scoped; output: Overview };
  sshConfig: { input: Scoped; output: SSHConfig };
  joinPreview: { input: Scoped & Target; output: Preview };
  leavePreview: { input: Scoped & Target; output: Preview };
  receipt: { input: Scoped & { receiptId: string }; output: RemoteResult };
};

export type MutationMap = {
  beginSignIn: { provider: "apple" | "google" | "github" };
  finishSignIn: { attempt: string; callback: string };
  cancelSignIn: { attempt: string };
  signOut: { userId: string };
  deleteAccount: { userId: string };
  setCloud: Target & { enabled: boolean; accountChoice?: "none" | "ownRelay" };
  setRelay: Target & { url: string | null; token?: string };
  setApproval: Target & { approval: "auto" | "code" };
  setAssistants: Target & { enabled: boolean };
  joinAccount: Target & { previewToken: string; userId: string };
  leaveAccount: Target & { previewToken: string };
  removeAccountComputer: { computerId: string; revision: string; userId: string };
  pairingOffer: Target & { shortCode: true };
  clearPairingOffer: { computerId: string };
  decidePairing: Target & { requestId: string; requestRevision: string; decision: "decline" | "approve" | "phoneOnly" | "joinAccount" };
  decideAccess: Target & { requestId: string; requestRevision: string; approve: boolean };
  revokeDevice: Target & { key: string };
  sshSave: { profile: Omit<SSHProfile, "id" | "revision" | "computerId">; existing: ProfileTarget | null };
  sshRemove: ProfileTarget;
  sshConnect: ProfileTarget;
  sshDisconnect: ProfileTarget;
  sshTrustHostKey: ProfileTarget & { challenge: string; fingerprints: string[] };
  sshInstall: ProfileTarget;
  sshConfigAccess: { access: "allowed" | "denied" };
  cloudSaveKey: { provider: string; key: string };
  cloudRemoveKey: { provider: string };
  cloudCreate: { provider: string; name: string };
  cloudRename: MachineTarget & { name: string };
  cloudDeleteSnapshots: MachineTarget;
  cloudDelete: MachineTarget;
};

export interface RemoteClient {
  scope(): string | null;
  revision(): number;
  readRemote<Method extends keyof ReadMap>(method: Method, body: ReadMap[Method]["input"]): Promise<{ scope: string; value: ReadMap[Method]["output"] }>;
  mutateRemote<Action extends keyof MutationMap>(action: Action, body: MutationMap[Action] & Scoped, label: string): Promise<RemoteResult>;
}

export function valueObject(value: Json | undefined): Record<string, Json> {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? value : {};
}

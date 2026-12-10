import type { MutationMap, Overview } from "./contract";
import { canCreate, canDeleteSnapshots } from "./model";

export function permitted<Action extends keyof MutationMap>(view: Overview, action: Action, input: MutationMap[Action], now = Date.now()): boolean {
  const body = input as Record<string, unknown>;
  const user = view.account.user;
  const managed = view.managed.find(item => item.id === body.computerId && item.revision === body.revision);
  const profile = view.ssh.profiles.find(item => item.id === body.profileId && item.revision === body.revision);
  const status = profile ? view.ssh.status[profile.id] : null;
  const machine = view.cloud.machines.find(item => item.cloudComputerId === body.cloudComputerId && item.revision === body.revision);
  const provider = view.cloud.providers.find(item => item.provider === body.provider);
  const signedIn = !!user && view.account.phase === "signedIn";
  if (action === "beginSignIn") return view.capabilities.account && view.account.configured && view.account.ready && ["signedOut", "verificationRequired"].includes(view.account.phase);
  if (action === "finishSignIn" || action === "cancelSignIn") return view.account.phase === "waitingForBrowser" && view.account.attempt === body.attempt;
  if (action === "signOut" || action === "deleteAccount") return signedIn && user?.userId === body.userId;
  if (action === "removeAccountComputer") return signedIn && user?.userId === body.userId && view.computers.some(item => item.computerId === body.computerId && item.revision === body.revision && !item.online && !item.cloud)
    && !view.managed.some(item => item.id === body.computerId);
  if (action === "clearPairingOffer") return view.managed.some(item => item.id === body.computerId);
  if (action.startsWith("ssh")) {
    if (!view.capabilities.ssh) return false;
    if (action === "sshConfigAccess") return true;
    if (action === "sshSave") {
      const existing = body.existing as { profileId: string; revision: string } | null;
      return existing === null || view.ssh.profiles.some(item => item.id === existing.profileId && item.revision === existing.revision);
    }
    if (!profile || !status) return false;
    if (action === "sshTrustHostKey") return status.kind === "confirmHostKey" && !!status.challenge && status.challenge === body.challenge
      && JSON.stringify(status.fingerprints) === JSON.stringify(body.fingerprints);
    if (action === "sshInstall") return view.capabilities.sshInstall && status.kind === "notInstalled" && status.shell !== "cmd" && status.shell !== "powershell";
    if (action === "sshConnect") return ["idle", "failed", "notInstalled"].includes(status.kind);
    if (action === "sshDisconnect") return ["connecting", "connected", "retrying", "installing", "confirmHostKey"].includes(status.kind);
    return action === "sshRemove";
  }
  if (action.startsWith("cloud")) {
    if (!signedIn || !view.capabilities.cloud || !view.cloud.loaded) return false;
    if (action === "cloudCreate") return canCreate(view, provider);
    if (action === "cloudSaveKey") return !!provider;
    if (action === "cloudRemoveKey") return !!provider?.credential && !view.cloud.machines.some(item => item.provider === body.provider);
    if (!machine) return false;
    return action !== "cloudDeleteSnapshots" || canDeleteSnapshots(machine);
  }
  if (!managed?.online || !managed.manageable) return false;
  if (action === "pairingOffer") return true;
  if (action === "revokeDevice") return managed.devices.some(device => device.key === body.key);
  if (action === "decideAccess") return managed.accessRequests.some(request => request.id === body.requestId && request.revision === body.requestRevision && request.expiresAt > now && (body.approve !== true || !!request.code));
  if (action === "decidePairing") return managed.pairingRequests.some(request => request.id === body.requestId && request.revision === body.requestRevision && request.expiresAt > now && (
    body.decision === "decline" || !!request.code && (body.decision === "joinAccount" ? request.canJoin : body.decision === "approve" ? !request.canJoin : body.decision === "phoneOnly" && request.canJoin && request.phoneOnly)));
  if (!managed.cloud) return false;
  if (action === "joinAccount") return signedIn && user?.userId === body.userId && managed.cloud.canJoinAccount && managed.cloud.relay !== "private";
  if (action === "leaveAccount") return !!managed.cloud.owner;
  if (action === "setApproval") return !!managed.cloud.owner;
  if (action === "setAssistants") return !!managed.cloud.owner && managed.cloud.assistants !== null;
  if (action === "setCloud") return !(body.enabled === true && managed.cloud.joinsAccountOnEnable && (!view.account.ready || signedIn && body.accountChoice !== "ownRelay"));
  if (action === "setRelay") return managed.cloud.enabled && (body.token === undefined || managed.cloud.relay === "private");
  return false;
}

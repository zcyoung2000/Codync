import type { CloudMachine, Overview, Provider, SSHProfile } from "./contract";

export type SSHDraft = { host: string; name: string; user: string; port: string; remotePort: string; identityFile: string };

export function sshDraft(profile: SSHProfile | null, remotePort: number): SSHDraft {
  return { host: profile?.host ?? "", name: profile?.name ?? "", user: profile?.user ?? "",
    port: profile?.port?.toString() ?? "", remotePort: String(profile?.remotePort ?? remotePort), identityFile: profile?.identityFile ?? "" };
}

export function profileInput(draft: SSHDraft): { profile: Omit<SSHProfile, "id" | "revision" | "computerId"> | null; error: string } {
  const host = draft.host.trim();
  const user = draft.user.trim();
  const port = draft.port.trim();
  const remotePort = draft.remotePort.trim();
  const inRange = (text: string) => /^\d+$/.test(text) && Number(text) >= 1 && Number(text) <= 65535;
  if (host.startsWith("-") || !/^[A-Za-z0-9._-]+$/.test(host)) return { profile: null, error: "请使用 SSH 别名或主机名，只能含字母、数字、点、短横线和下划线。" };
  if (user && !/^[A-Za-z_][A-Za-z0-9._-]*$/.test(user)) return { profile: null, error: "SSH 用户名无效。" };
  if (port && !inRange(port)) return { profile: null, error: "SSH 端口必须为 1 到 65535 的整数。" };
  if (!inRange(remotePort)) return { profile: null, error: "Codync 端口必须为 1 到 65535 的整数。" };
  const identityFile = draft.identityFile.trim();
  if (identityFile && !/^(?:\/|[A-Za-z]:[\\/]|\\\\[^\\]+\\[^\\]+)/.test(identityFile)) return { profile: null, error: "密钥文件必须使用完整绝对路径。" };
  return { profile: { host, user: user || null, port: port ? Number(port) : null, remotePort: Number(remotePort), identityFile: identityFile || null, name: draft.name.trim() }, error: "" };
}

export function canCreate(view: Overview, provider: Provider | undefined): boolean {
  return view.account.phase === "signedIn" && view.capabilities.cloud && view.cloud.loaded && view.cloud.available
    && view.cloud.machines.length < view.cloud.limit && !!provider?.credential && provider.credential.blocking !== true;
}

export function canDeleteSnapshots(machine: CloudMachine): boolean {
  return machine.snapshots !== false && !(machine.computerId === null && machine.state !== "failed");
}

export function machineStatus(machine: CloudMachine, provider?: Provider): string {
  if (provider?.credential?.problem) return provider.credential.problem;
  if (!machine.computerId && machine.state !== "failed") return "正在准备云电脑…";
  return { starting: "正在启动", running: "运行中", stopping: "正在休眠", stopped: "休眠中，发消息时唤醒", failed: "启动失败" }[machine.state];
}

export function safeWebUrl(raw: string): boolean {
  return /^https:\/\/[^\s/@?#]+(?:[/?#][^\s]*)?$/i.test(raw) && !raw.includes("\\");
}

export function validCallback(raw: string, scheme: string): boolean {
  if (raw.length > 16384 || !/^[a-z][a-z0-9+.-]*$/i.test(scheme)) return false;
  const prefix = `${scheme.toLowerCase()}://callback`;
  const lower = raw.toLowerCase();
  return lower.startsWith(prefix) && /^[/?]?$/.test(raw.slice(prefix.length).split("?")[0]) && !raw.includes("#")
    && (raw.match(/(?:\?|&)rotating_token_nonce=/g)?.length ?? 0) <= 1;
}

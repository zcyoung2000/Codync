import { signal } from "nsh";
import type { RemoteSessionClient, RemoteNativePort } from "../features/remote/session-contract";
import { attachRemoteCallbacks } from "../features/remote/system";
import { createRemoteSessionClient } from "./remote-session";
import { object } from "../features/contracts";

export type RemoteAppStatus = "disabled" | "notStarted" | "starting" | "active" | "failed" | "closed";

export type RemoteAppPort = RemoteNativePort & {
  configureRemote(body: unknown): unknown;
  startRemote(): unknown;
  close(): void;
  dispose(): void;
};

export type RemoteAppRuntime = {
  client: RemoteSessionClient;
  status(): RemoteAppStatus;
  error(): string;
  activate(): Promise<boolean>;
  close(): void;
};

export type RemoteAppConfig = {
  environment: string;
  clerkPublishableKey: string;
  cloudURL: string;
};

type RuntimeOptions = { activationEnabled?: boolean; attachCallbacks?: (client: RemoteSessionClient) => () => void; pollMs?: number };
const runtimes = new WeakMap<RemoteAppPort, RemoteAppRuntime>();

function configuredReply(value: unknown, config: RemoteAppConfig): boolean {
  const reply = object(value);
  const configuration = object(reply.configuration);
  return reply.ok === true && reply.configured === true && reply.active === false
    && configuration.environment === config.environment && configuration.cloudURL === config.cloudURL
    && configuration.callbackScheme === "dev.codync.desktop.nsh" && configuration.bundleId === "dev.codync.desktop.nsh"
    && configuration.callbackURI === "dev.codync.desktop.nsh://callback";
}

export function createRemoteAppRuntime(native: RemoteAppPort, config: RemoteAppConfig, options: RuntimeOptions = {}): RemoteAppRuntime {
  const existing = runtimes.get(native);
  if (existing) return existing;
  const client = createRemoteSessionClient(native);
  const status = signal<RemoteAppStatus>("notStarted");
  const error = signal("");
  const attachCallbacks = options.attachCallbacks ?? attachRemoteCallbacks;
  const pollMs = options.pollMs ?? 250;
  const activationEnabled = options.activationEnabled ?? false;
  let startAttempted = false;
  let startAccepted = false;
  let closed = false;
  let configurationReady = false;
  let timer: ReturnType<typeof setInterval> | null = null;
  let detachCallbacks: (() => void) | null = null;

  const update = () => {
    const lifecycle = client.lifecycle();
    if (closed || lifecycle.phase === "closed") status.set("closed");
    else if (error()) status.set("failed");
    else if (lifecycle.phase === "failed" || startAttempted && !lifecycle.active && lifecycle.phase !== "starting") status.set("failed");
    else if (lifecycle.active && lifecycle.scope) status.set("active");
    else if (startAttempted || lifecycle.active || lifecycle.phase === "starting") status.set("starting");
    else status.set(activationEnabled ? "notStarted" : "disabled");
  };
  const sync = () => { client.sync(); update(); };

  try {
    const reply = native.configureRemote({
      environment: config.environment,
      clerkPublishableKey: config.clerkPublishableKey,
      cloudURL: config.cloudURL,
      callbackScheme: "dev.codync.desktop.nsh",
      bundleId: "dev.codync.desktop.nsh",
    });
    if (!configuredReply(reply, config)) throw new Error("Remote 构建配置未通过原生校验；未启用账户服务。");
    configurationReady = true;
  } catch (reason) {
    error.set(reason instanceof Error ? reason.message : "Remote 构建配置未通过原生校验；未启用账户服务。");
    status.set("failed");
  }
  sync();

  const runtime: RemoteAppRuntime = {
    client,
    status,
    error,
    async activate() {
      if (closed || !configurationReady || !activationEnabled) return false;
      if (startAttempted) return startAccepted;
      startAttempted = true;
      status.set("starting");
      error.set("");
      let accepted = false;
      try {
        const reply = object(native.startRemote());
        accepted = reply.ok === true && reply.configured === true && reply.active === true;
      } catch {
        accepted = false;
      }
      if (!accepted) {
        error.set("Remote 原生会话未接受显式启用；本次不自动重试。");
        status.set("failed");
        return false;
      }
      startAccepted = true;
      sync();
      try {
        detachCallbacks = attachCallbacks(client);
        if (pollMs > 0) timer = setInterval(sync, pollMs);
      } catch {
        error.set("Remote 生命周期监听安装失败；会话已关闭，未继续接收登录回调。");
        runtime.close();
        return false;
      }
      sync();
      return true;
    },
    close() {
      if (closed) return;
      closed = true;
      try { detachCallbacks?.(); } catch {}
      detachCallbacks = null;
      if (timer) clearInterval(timer);
      timer = null;
      client.stop();
      status.set("closed");
      try { native.close(); } catch {}
      try { native.dispose(); } catch {}
    },
  };
  runtimes.set(native, runtime);
  return runtime;
}

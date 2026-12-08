import type { MutationMap, RemoteClient } from "./contract";

export type RemoteAction = keyof MutationMap;
export type RemoteOutcome = "queued" | "dispatched" | "unknown" | "succeeded" | "failed" | "notSent";
export type RemotePhase = "unobserved" | "notStarted" | "starting" | "ready" | "pending" | "transitioning" | "unknownLocked" | "blocked" | "failed" | "closed";

export type RemoteReceipt = {
  id: string;
  scope: string;
  action: RemoteAction;
  outcome: RemoteOutcome;
  nextScope: string | null;
  acknowledgement: "retained" | "consumed" | "pending" | "unconfirmed";
};

export type RemoteLifecycle = {
  phase: RemotePhase;
  configured: boolean;
  active: boolean;
  scope: string | null;
  revision: number;
  epoch: number;
  locked: boolean;
  error: string | null;
  pending: { scope: string; action: RemoteAction; id: string | null; unknown: boolean } | null;
  receipts: readonly RemoteReceipt[];
};

export interface RemoteNativePort {
  poll(): unknown;
  readRemote(method: string, body: unknown): Promise<unknown>;
  mutateRemote(action: string, body: unknown, label: string): Promise<unknown>;
  acknowledge(body: { expectedScope: string; originalScope: string; receiptId: string }): Promise<unknown>;
}

export interface RemoteSessionClient extends RemoteClient {
  lifecycle(): RemoteLifecycle;
  sync(): void;
  consumeReceipt(originalScope: string, receiptId: string): boolean;
  acknowledgeReceipt(originalScope: string, receiptId: string): Promise<boolean>;
  stop(): void;
}

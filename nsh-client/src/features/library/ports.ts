import type { FeatureClient, MutationResult } from "../contracts";
import { parseCard, parseWindow, type Artifact, type CardIntent, type EventWindow } from "./model";

export interface LibrarySendPort {
  draft(key: string): string;
  setDraft(key: string, text: string): void;
  send(input: { botId: string; artifactId: string; entryId: string; text: string }): Promise<MutationResult>;
  reconcile(id: string): Promise<MutationResult>;
  recorded?(id: string): void;
}

export type RenameLock = { id: string; outcome: "pending" | "unknown"; baseline: Artifact; title: string; message: string; observed?: Artifact };
export type SendLock = { id: string; outcome: "pending" | "unknown"; text: string; message: string; reconciling?: boolean };
type Sink = { events(frame: EventWindow): void; invalid(message: string): void; open(intent: CardIntent): void; change(): void };
type Hub = { frame: EventWindow | null; intent: CardIntent | null; sinks: Set<Sink>; busy: boolean; send: LibrarySendPort | null; renames: Map<string, RenameLock>; sends: Map<string, SendLock> };
const hubs = new WeakMap<FeatureClient, Hub>();

function hub(client: FeatureClient): Hub {
  let value = hubs.get(client);
  if (!value) { value = { frame: null, intent: null, sinks: new Set(), busy: false, send: null, renames: new Map(), sends: new Map() }; hubs.set(client, value); }
  return value;
}

export function receiveLibraryEvents(client: FeatureClient, value: unknown): void {
  const state = hub(client);
  try {
    state.frame = parseWindow(value);
    for (const sink of state.sinks) sink.events(state.frame);
  } catch {
    state.frame = null;
    for (const sink of state.sinks) sink.invalid("Library 事件投影无效；已清除旧内容可信状态");
  }
}

export function openLibraryArtifact(client: FeatureClient, message: unknown): boolean {
  const botId = client.botId();
  if (!botId || !client.online()) return false;
  try {
    const state = hub(client);
    const intent = parseCard(message, botId);
    if (state.sinks.size) for (const sink of state.sinks) sink.open(intent);
    else state.intent = intent;
    return true;
  } catch { return false; }
}

export function bindLibrarySend(client: FeatureClient, port: LibrarySendPort): () => void {
  const state = hub(client);
  state.send = port;
  mutationChanged(client);
  return () => { if (state.send === port) { state.send = null; mutationChanged(client); } };
}

export function sendPort(client: FeatureClient): LibrarySendPort | null { return hub(client).send; }
export function renameLocks(client: FeatureClient): Map<string, RenameLock> { return hub(client).renames; }
export function sendLocks(client: FeatureClient): Map<string, SendLock> { return hub(client).sends; }
export function mutationChanged(client: FeatureClient): void { for (const sink of hub(client).sinks) sink.change(); }
export function invalidateLibraryReads(client: FeatureClient, message: string): void { for (const sink of hub(client).sinks) sink.invalid(message); }

export function attach(client: FeatureClient, sink: Sink): () => void {
  const state = hub(client);
  if (state.sinks.size >= 2) throw new Error("Library 同时打开的页面过多");
  state.sinks.add(sink);
  if (state.frame) sink.events(state.frame);
  if (state.intent) { const intent = state.intent; state.intent = null; sink.open(intent); }
  return () => { state.sinks.delete(sink); };
}

export function acquire(client: FeatureClient): (() => void) | null {
  const state = hub(client);
  if (state.busy) return null;
  state.busy = true;
  return () => { state.busy = false; };
}

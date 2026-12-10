import type { JsonObject, MutationResult } from "../contracts";
import type { ChatSession } from "./session";

export interface ChatTarget {
  botId: string;
  taskId?: string;
  threadId?: string;
  epoch: number;
}

export interface ChatBot {
  id: string;
  name: string;
  online: boolean;
  description?: string;
  avatarColor?: string;
  avatarShape?: string;
  skills?: readonly string[];
}

export interface ChatEntry {
  id: string;
  botId: string;
  seq: number;
  rev?: number;
  kind: string;
  text: string;
  data: JsonObject;
  local?: boolean;
}

export interface ReplyQuote {
  id: string;
  author: string;
  text: string;
  part?: boolean;
  artifact?: string;
}

export interface Upload {
  id: string;
  name: string;
  size: number;
  type: string;
}

export interface ChatDraft {
  version: number;
  text: string;
  files: Upload[];
  reply: ReplyQuote | null;
}

export interface DraftInsertion {
  target: ChatTarget;
  version: number;
}

export interface ComposerDraftSnapshot {
  target: ChatTarget;
  text: string;
  revision: number;
}

export interface ComposerAccessoryContext {
  target: ChatTarget;
  getDraft(): ComposerDraftSnapshot;
  busy(): boolean;
  readOnly(): boolean;
  unknown(): boolean;
  disabled(): boolean;
  capture(): DraftInsertion | null;
  set(ticket: DraftInsertion, text: string): boolean;
  append(ticket: DraftInsertion, text: string): boolean;
}

export interface SendReceipt {
  id: string;
  commandId?: string;
  target: ChatTarget;
  outcome: "sent" | "notSent" | "rejected" | "unknown";
  message: string;
  nonce?: string;
  disposition?: "accepted" | "queued";
}

export interface EntryTarget {
  botId: string;
  id: string;
  seq: number;
}

export interface ReactionObservation {
  target: EntryTarget;
  rev: number;
  reactions: string[];
  source: "canonical" | "freshRead" | "event";
}

export interface ReactionResult extends Omit<MutationResult, "target"> {
  target: EntryTarget;
  observation?: ReactionObservation;
}

export interface Attachment {
  id: string;
  name: string;
  size: number;
  kind: "attachment" | "shared";
  sha256?: string;
  type?: string;
}

export interface FilePreview {
  target: EntryTarget;
  fileId: string;
  verified: true;
  kind: "text" | "image";
  text?: string;
  src?: string;
  truncated?: boolean;
}

export interface ChatThread {
  botId: string;
  taskId: string;
  threadId: string;
  title: string;
  status: string;
}

export type EntryAction =
  | { kind: "permission"; entry: EntryTarget; optionId: string }
  | { kind: "decision"; entry: EntryTarget; choice: string }
  | { kind: "steer" | "unqueue"; entry: EntryTarget };

export interface ActionReceipt extends Omit<MutationResult, "target"> {
  target: ChatTarget;
  entry?: EntryTarget;
}

export interface Conversation {
  session: ChatSession;
  target(): ChatTarget | null;
  bots(): readonly ChatBot[];
  bot(): ChatBot | null;
  messages(): readonly ChatEntry[];
  threads(): readonly ChatThread[];
  history(): { loading: boolean; loadingOlder: boolean; hasOlder: boolean; error: string; olderError?: boolean; olderUnavailableReason?: string; refreshUnavailableReason?: string };
  activity(): {
    working: boolean;
    canStop: boolean;
    talk: boolean | null;
    talkFiles: boolean | null;
    readOnlyReason?: string;
    canQueueActions: boolean;
  };
  send(target: ChatTarget, text: string, files: readonly Upload[], reply: ReplyQuote | null): Promise<SendReceipt>;
  reviewSend(target: ChatTarget, requestId: string): Promise<SendReceipt>;
  stop(target: ChatTarget): Promise<ActionReceipt>;
  reviewStop?: (target: ChatTarget, requestId: string) => Promise<ActionReceipt>;
  loadOlder(target: ChatTarget): Promise<void>;
  refresh(target: ChatTarget): Promise<void>;
  selectThread(target: ChatTarget, thread: ChatThread | null): Promise<void>;
  createThreadFromEntry?: (target: ChatTarget, entry: EntryTarget, expectedQuote: string, expectedRev: number | undefined, instruction: string) => Promise<MutationResult>;
  action(target: ChatTarget, action: EntryAction): Promise<ActionReceipt>;
  react(target: ChatTarget, entry: EntryTarget, emoji: string): Promise<ReactionResult>;
  readReactions(target: ChatTarget, entry: EntryTarget): Promise<ReactionResult>;
  stageUpload(target: ChatTarget, file: File): Promise<Upload>;
  discardUpload?: (target: ChatTarget, upload: Upload) => Promise<void>;
  sharedFiles(target: ChatTarget): readonly { entry: EntryTarget; file: Attachment }[];
  readAttachment(target: ChatTarget, entry: EntryTarget, file: Attachment): Promise<FilePreview>;
  saveAttachment?: (target: ChatTarget, entry: EntryTarget, file: Attachment) => Promise<ActionReceipt>;
  openArtifact?: (target: ChatTarget, entry: EntryTarget) => boolean;
  acknowledgeSavedDrafts?: (source: "chat" | "library") => void;
}

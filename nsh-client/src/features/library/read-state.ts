import type { FeatureClient } from "../contracts";
import { invalidateLibraryReads } from "./ports";

export type LibraryReadState = Readonly<{
  sessionId: string;
  generation: string;
  contextKey: string;
  mainChat: boolean;
  readArtifact: "whole-v1" | null;
  readUpload: "whole-v1" | null;
  readFile: "library-entry-chunks-v1" | null;
}>;

const states = new WeakMap<FeatureClient, LibraryReadState>();

export function receiveLibraryReadState(client: FeatureClient, value: LibraryReadState | null): void {
  const previous = states.get(client);
  const valid = value && typeof value.sessionId === "string" && value.sessionId.length > 0 && value.sessionId.length <= 200
    && typeof value.generation === "string" && value.generation.length > 0 && value.generation.length <= 200
    && typeof value.contextKey === "string" && value.contextKey.length > 0 && value.contextKey.length <= 2048
    && typeof value.mainChat === "boolean" && (value.readArtifact === null || value.readArtifact === "whole-v1")
    && (value.readUpload === null || value.readUpload === "whole-v1")
    && (value.readFile === null || value.readFile === "library-entry-chunks-v1");
  const next = value && valid ? Object.freeze({ sessionId: value.sessionId, generation: value.generation, contextKey: value.contextKey, mainChat: value.mainChat,
    readArtifact: value.readArtifact, readUpload: value.readUpload, readFile: value.readFile }) : null;
  if ((previous && next && JSON.stringify(previous) === JSON.stringify(next)) || (!previous && !next)) return;
  if (next) states.set(client, next); else states.delete(client);
  invalidateLibraryReads(client, next ? "Library 读取上下文或能力已变化；重新读取当前目标" : "当前桥尚未接通 Library 内容读取能力");
}

export function captureLibraryRead(client: FeatureClient, method: "readArtifact" | "readUpload" | "readFile", botId: string) {
  const state = states.get(client);
  if (!state || !state[method]) throw new Error(`当前桥尚未接通 ${method} 能力；未发起读取`);
  if (!client.online() || client.botId() !== botId) throw new Error("Library 读取 Bot 或连接已变化");
  if (method !== "readFile" && !state.mainChat) throw new Error("当前桥尚未接通线程中的产物或上传读取；请返回主聊天");
  return { generation: state.generation, current: () => states.get(client) === state && client.online() && client.botId() === botId };
}

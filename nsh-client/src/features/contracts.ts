export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
export type JsonObject = { [key: string]: Json };
export type FeatureIdentity = { sessionId: string; generation: string; botId: string | null; mainChat: boolean; selectionGeneration: string };

export type MutationResult = {
  id: string;
  outcome: "succeeded" | "failed" | "notSent" | "unknown";
  message: string;
  value?: Json;
  evidence?: Json;
  method?: string;
  scope?: string;
  target?: JsonObject;
};

export interface FeatureClient {
  online(): boolean;
  botId(): string | null;
  botConfig(): JsonObject;
  read(method: string, body: JsonObject): Promise<Json>;
  mutate(method: string, body: JsonObject, label: string): Promise<MutationResult>;
  notify(message: string): void;
  context?(): FeatureIdentity | null;
  connectorOauth?(id: string, consume: (value: JsonObject) => boolean): Promise<MutationResult>;
  routineWebhook?(target: { botId: string; id: string; rotate: boolean }, consume: (value: JsonObject) => boolean): Promise<MutationResult>;
  saveArtifact?(requestId: string, artifact: JsonObject): Promise<JsonObject>;
  cancelArtifactSave?(requestId: string, generation: string): boolean;
  openArtifactInBrowser?(requestId: string, artifact: JsonObject): Promise<JsonObject>;
  cancelArtifactOpen?(requestId: string, generation: string): boolean;
  saveBotFile?(requestId: string, target: JsonObject): Promise<JsonObject>;
  cancelBotFileSave?(requestId: string, generation: string): boolean;
}

export function object(value: unknown): JsonObject {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? value as JsonObject : {};
}

export function array(value: unknown): Json[] {
  return Array.isArray(value) ? value as Json[] : [];
}

export function string(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

export function number(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

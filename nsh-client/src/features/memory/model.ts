import type { Json, JsonObject } from "../contracts";

export type Section = "shared" | "bot" | "dreams" | "project";
export type Setting = "sharedMemory" | "harnessMemory";
export type MemoryContext = {
  botId: string | null;
  online: boolean;
  supported: boolean;
  backend: string;
  folder: string;
  shared: boolean | null;
  harness: boolean | null;
  harnessShared: boolean;
  memoryRev: number | null;
};
export type Fact = {
  id: string;
  text: string;
  author: string;
  authorBot: string | null;
  at: number;
  state: string;
  evidence: string[];
};
export type Layer = { entries: Fact[]; used: number; cap: number };
export type Note = {
  name: string;
  description: string | null;
  tokens: number;
  deleted: boolean;
  version: number;
  hash: string;
  at: number;
};
export type Notes = { files: Note[]; folder: string };
export type Dream = {
  id: number;
  at: number;
  undone: boolean;
  added: { id: string; text: string }[];
  archived: { id: string; text: string }[];
  files: { name: string; shared: boolean; version: number }[];
};
export type MemoryView = {
  shared: boolean;
  yours: Layer;
  bot: Layer;
  files: { yours: Notes; bot: Notes; cap: number; folderCap: number } | null;
  dreams: Dream[];
  project: { path: string; text: string } | null;
  memoryRev: number;
};
export type FileTarget = {
  botId: string;
  shared: boolean;
  name: string;
  version: number;
  hash: string;
  memoryRev: number;
};
export type Version = {
  id: number;
  content: string | null;
  author: string;
  authorBot: string | null;
  cause: string;
  at: number;
  rev: number;
};
export type FileDetail = {
  content: string | null;
  hash: string | null;
  path: string;
  versions: Version[];
};

export function context(botId: string | null, online: boolean, config: JsonObject): MemoryContext {
  return {
    botId,
    online,
    supported: config.deleted !== true && config.kind !== "group" && config.kind !== "thread"
      && config.backend !== "group" && config.offline !== true && config.status !== "offline"
      && (config.id === undefined || config.id === botId),
    backend: typeof config.backend === "string" ? config.backend : "",
    folder: typeof config.cwd === "string" ? config.cwd : "",
    shared: typeof config.sharedMemory === "boolean" ? config.sharedMemory : null,
    harness: typeof config.harnessMemory === "boolean" ? config.harnessMemory : null,
    harnessShared: config.harnessMemoryShared === true,
    memoryRev: typeof config.memoryRev === "number" && Number.isSafeInteger(config.memoryRev)
      && config.memoryRev >= 0 ? config.memoryRev : null,
  };
}

export function selectionKey(value: MemoryContext): string {
  return JSON.stringify([value.botId, value.online, value.supported, value.backend, value.folder,
    value.shared, value.harness, value.harnessShared]);
}

export function canRead(value: MemoryContext): boolean {
  return value.botId !== null && value.botId.length > 0 && value.online && value.supported;
}

export function settingValue(value: MemoryContext, field: Setting): boolean | null {
  return field === "sharedMemory" ? value.shared : value.harness;
}

function record(value: unknown): JsonObject {
  if (value === null || typeof value !== "object" || Array.isArray(value)) throw new Error("Memory 响应不是有效对象。");
  return value as JsonObject;
}

function text(value: unknown): string {
  if (typeof value !== "string") throw new Error("Memory 响应的文本字段无效。");
  return value;
}

function nullableText(value: unknown): string | null {
  return value === null ? null : text(value);
}

function integer(value: unknown, unsigned = false): number {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || (unsigned && value < 0)) {
    throw new Error("Memory 响应的整数超出可安全显示范围。");
  }
  return value;
}

function boolean(value: unknown): boolean {
  if (typeof value !== "boolean") throw new Error("Memory 响应的开关字段无效。");
  return value;
}

function list(value: unknown): Json[] {
  if (!Array.isArray(value)) throw new Error("Memory 响应的列表字段无效。");
  return value as Json[];
}

function owner(value: JsonObject, expected: string | null): void {
  if (nullableText(value.bot) !== expected) throw new Error("Memory 内容所属 Bot 或共享层不匹配。");
}

function unique<T>(values: T[], key: (value: T) => string): T[] {
  const keys = values.map(key);
  if (new Set(keys).size !== keys.length || keys.some(value => value.length === 0)) {
    throw new Error("Memory 列表的身份为空或重复。");
  }
  return values;
}

function layer(value: unknown, botId: string | null): Layer {
  const source = record(value);
  return {
    used: integer(source.used, true), cap: integer(source.cap, true),
    entries: unique(list(source.entries).map(item => {
      const entry = record(item);
      owner(entry, botId);
      return {
        id: String(integer(entry.id)), text: text(entry.text), author: text(entry.author),
        authorBot: nullableText(entry.authorBot), at: integer(entry.updatedAt),
        state: text(entry.state), evidence: list(entry.evidence).map(text),
      };
    }), entry => entry.id),
  };
}

function notes(value: unknown, botId: string | null): Notes {
  const source = record(value);
  return {
    folder: text(source.folder),
    files: unique(list(source.files).map(item => {
      const note = record(item);
      owner(note, botId);
      return {
        name: text(note.name), description: nullableText(note.description), tokens: integer(note.tokens, true),
        deleted: boolean(note.deleted), version: integer(note.version), hash: text(note.hash), at: integer(note.updatedAt),
      };
    }), note => note.name),
  };
}

export function parseMemory(value: Json, botId: string): MemoryView {
  const source = record(value);
  const files = source.files == null ? null : record(source.files);
  const project = source.projectMemory == null ? null : record(source.projectMemory);
  const changes = (value: unknown) => unique(list(value).map(item => {
    const entry = record(item);
    return { id: String(integer(entry.id)), text: text(entry.text) };
  }), entry => entry.id);
  const dreams = unique(list(source.dreams).map(item => {
    const dream = record(item);
    owner(dream, botId);
    return {
      id: integer(dream.id), at: integer(dream.at), undone: boolean(dream.undone),
      added: changes(dream.added), archived: changes(dream.archived),
      files: dream.files === undefined ? [] : list(dream.files).map(item => {
        const file = record(item);
        return { name: text(file.name), shared: boolean(file.shared), version: integer(file.version) };
      }),
    };
  }), dream => String(dream.id));
  return {
    shared: boolean(source.shared), yours: layer(source.yours, null), bot: layer(source.bot, botId),
    files: files === null ? null : {
      yours: notes(files.yours, null), bot: notes(files.bot, botId),
      cap: integer(files.cap, true), folderCap: integer(files.folderCap, true),
    },
    dreams, project: project === null ? null : { path: text(project.path), text: text(project.text) },
    memoryRev: integer(source.memoryRev, true),
  };
}

export function parseFile(value: Json, target: FileTarget): FileDetail {
  const source = record(value);
  if (text(source.file) !== target.name || boolean(source.shared) !== target.shared) {
    throw new Error("笔记响应的文件或共享层身份不匹配。");
  }
  const content = nullableText(source.content);
  const hash = nullableText(source.hash);
  if ((content === null) !== (hash === null)) throw new Error("笔记正文与删除状态不一致。");
  if (content !== null && hash !== target.hash) throw new Error("笔记在列表加载后已变化；请刷新列表再打开。");
  const versions = unique(list(source.versions).map(item => {
    const version = record(item);
    owner(version, target.shared ? null : target.botId);
    if (text(version.name) !== target.name) throw new Error("历史版本的文件身份不匹配。");
    return {
      id: integer(version.id), content: nullableText(version.content), author: text(version.author),
      authorBot: nullableText(version.authorBot), cause: text(version.cause), at: integer(version.at),
      rev: integer(version.rev, true),
    };
  }), version => String(version.id)).sort((left, right) => right.id - left.id);
  if (versions.length > 20) throw new Error("笔记历史超过官方 20 个版本的返回上限。");
  if (content !== null && !versions.some(version => version.id === target.version && version.content === content)) {
    throw new Error("笔记当前内容与列表版本不一致；请刷新列表。");
  }
  return { content, hash, path: text(source.path), versions };
}

export function author(name: string, botId: string | null): string {
  if (name === "user" || name === "computer") return "你写的";
  if (name === "bot") return botId ? `Bot ${botId} 记住的` : "Bot 记住的";
  if (name === "dream") return "Dreams 整理";
  if (name === "imported") return "导入的记忆";
  return name;
}

export function date(at: number): string {
  const value = new Date(at);
  return Number.isNaN(value.getTime()) ? String(at) : value.toISOString().replace("T", " ").slice(0, 19) + " UTC";
}

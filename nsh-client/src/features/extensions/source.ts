import { Buffer } from "buffer";
import { object, string, type JsonObject } from "../contracts";

function bounded(value: unknown, max: number, empty = true): value is string {
  return typeof value === "string" && (empty || !!value.trim()) && !value.includes("\0") && Buffer.byteLength(value, "utf8") <= max;
}

export function connectorSourceURL(value: string): boolean {
  try {
    const parsed = new URL(value);
    const host = parsed.hostname;
    const loopback = host === "localhost" || host === "[::1]" || /^127(?:\.[0-9]{1,3}){3}$/.test(host);
    return !!parsed.hostname && !/^[a-z][a-z0-9+.-]*:\/\/[^/?#]*@/i.test(value) && !parsed.hash && (parsed.protocol === "https:" || parsed.protocol === "http:" && loopback);
  } catch { return false; }
}

export function connectorPatch(raw: string, headers: boolean): JsonObject | undefined {
  if (!raw.trim()) return undefined;
  let decoded: unknown;
  try { decoded = JSON.parse(raw); } catch { throw new Error("配置变更需要 JSON 对象；null 删除一项，字符串替换一项。"); }
  if (!decoded || typeof decoded !== "object" || Array.isArray(decoded) || Object.keys(decoded).length > 100) throw new Error("配置变更最多 100 项。");
  const seen = new Set<string>();
  for (const [key, value] of Object.entries(decoded)) {
    const identity = headers ? key.toLowerCase() : key;
    if (!bounded(key, 200, false) || seen.has(identity) || headers && !/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/.test(key)) throw new Error("配置名称无效或重复；请求头名称不区分大小写。");
    if (value !== null && (!bounded(value, 64 * 1024) || headers && /[\r\n\u0000-\u0008\u000b-\u001f\u007f]/.test(value))) throw new Error("配置值需要不超过 64 KiB 的字符串或 null。");
    seen.add(identity);
  }
  return decoded as JsonObject;
}

export function connectorSourceEdit(original: JsonObject, draft: { name: string; description: string; source: string; args: string; patch: string }): JsonObject {
  const id = string(original.id);
  if (!id || original.registryName || !["local", "remote"].includes(string(original.kind))) throw new Error("只有已安装的自定义源可编辑；目录管理的 Connector 由 Host 管理。");
  if (!bounded(draft.name, 200) || !bounded(draft.description, 32000)) throw new Error("名称或说明超过字节预算。");
  const body: JsonObject = { id };
  if (draft.name !== original.name) body.name = draft.name;
  if (draft.description !== string(original.description)) body.description = draft.description;
  const remote = original.kind === "remote";
  const sourceKey = remote ? "url" : "command";
  if (draft.source !== original[sourceKey]) {
    if (!bounded(draft.source, 4096, false) || remote && !connectorSourceURL(draft.source)) throw new Error("源需要有效命令，或 HTTPS/本机回环 HTTP URL，且不能含用户信息或片段。");
    body[sourceKey] = draft.source;
  }
  const patch = connectorPatch(draft.patch, remote);
  if (patch !== undefined) body[remote ? "headers" : "env"] = patch;
  if (remote && body.url !== undefined && patch === undefined) throw new Error("更换 URL 必须明确提供替换请求头；输入 {} 表示清空。");
  if (remote && ["signedIn", "signedOut"].includes(string(original.auth)) && Object.keys(patch ?? {}).some(key => key.toLowerCase() === "authorization")) throw new Error("OAuth 管理的 Authorization 不能手动修改。");
  if (!remote && draft.args.trim()) {
    let args: unknown;
    try { args = JSON.parse(draft.args); } catch { throw new Error("参数需要 JSON 字符串数组或 null；留空保留现有参数。"); }
    if (args !== null && (!Array.isArray(args) || args.length > 100 || args.some(value => !bounded(value, 4096)))) throw new Error("参数最多 100 个字符串，每项最多 4096 字节。");
    body.args = args as JsonObject["args"];
  }
  if (Object.keys(body).length === 1) throw new Error("尚未提供配置变更。");
  if (Buffer.byteLength(JSON.stringify(body), "utf8") > 60 * 1024) throw new Error("变更超过应用 60 KiB 预检预算；未提交。");
  return body;
}

export function canonicalConnectorEdit(value: unknown, evidence: unknown, id: string): boolean {
  const answer = object(value); const connector = object(answer.connector); const verify = answer.verify;
  const keys = ["id", "name", "description", "registryName", "kind", "command", "url", "keys", "auth", "canSignIn"];
  return object(evidence).kind === "canonical" && connector.id === id && bounded(connector.name, 512, false)
    && ["local", "remote"].includes(string(connector.kind)) && ["none", "signedIn", "signedOut"].includes(string(connector.auth))
    && (connector.kind === "local" ? bounded(connector.command, 4096, false) : bounded(connector.url, 4096, false))
    && typeof connector.canSignIn === "boolean" && Array.isArray(connector.keys) && connector.keys.length <= 100 && connector.keys.every(key => bounded(key, 512, false))
    && Object.keys(connector).every(key => keys.includes(key))
    && (verify === null || object(verify).status === "ready" && Object.keys(object(verify)).every(key => ["status", "toolCount"].includes(key)) && (object(verify).toolCount === undefined || typeof object(verify).toolCount === "number" && Number.isInteger(object(verify).toolCount) && Number(object(verify).toolCount) >= 0 && Number(object(verify).toolCount) <= 100000));
}

export function connectorOauthValue(value: unknown): JsonObject | null {
  const result = object(value); const url = string(result.url);
  if (!bounded(url, 16 * 1024, false) || !connectorSourceURL(url) || result.callback !== "host" || result.code !== undefined && !bounded(result.code, 256, false)) return null;
  const parsed = new URL(url);
  for (const key of parsed.searchParams.keys()) if (/token|secret|authorization/i.test(key)) return null;
  return { url, callback: "host", ...(result.code === undefined ? {} : { code: result.code }) };
}

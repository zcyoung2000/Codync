import { Buffer } from "buffer";
import { object, type FeatureClient, type JsonObject, type MutationResult } from "../contracts";

export type ConnectorMode = "command" | "url";
export type ConnectorPreview = { name: string; kind: ConnectorMode; environment: number; headers: number };
export type ConnectorRequest = { method: "installConnector" | "importConnectors"; body: JsonObject; preview: ConnectorPreview[] };
export type ConnectorAttempt = { state: "idle" | "pending" | "succeeded" | "failed" | "notSent" | "unknown"; id: string; message: string };
type Ledger = { attempt: ConnectorAttempt; listeners: Set<() => void> };
const ledgers = new WeakMap<FeatureClient, Ledger>();

function fail(message: string): never { throw new Error(message); }
function record(value: unknown): value is Record<string, unknown> { return value !== null && typeof value === "object" && !Array.isArray(value); }
function bounded(value: unknown, maximum: number, empty = false): value is string {
  return typeof value === "string" && Buffer.byteLength(value, "utf8") <= maximum && (empty || value.trim().length > 0) && !value.includes("\0");
}

function stringMap(value: unknown, label: string): Record<string, string> {
  if (!record(value) || Object.keys(value).length > 100) fail(`${label}需要字符串映射，最多 100 项。`);
  if (Object.entries(value).some(([key, setting]) => !bounded(key, 200) || !bounded(setting, 4096, true))) fail(`${label}名称最多 200 UTF-8 字节，值最多 4096 字节，且不能含 NUL。`);
  return Object.fromEntries(Object.entries(value)) as Record<string, string>;
}

function requestBudget(body: JsonObject): JsonObject {
  if (Buffer.byteLength(JSON.stringify(body), "utf8") > 60 * 1024) fail("安装配置超过当前 60 KiB 预检预算；请拆分配置。桥的完整命令另有 64 KiB 上限。");
  return body;
}

function remoteURL(value: unknown, allowLoopback: boolean): string {
  if (!bounded(value, 4096)) fail("需要有效且不超过 4096 UTF-8 字节的远端 URL。");
  let parsed: URL;
  try { parsed = new URL(value); } catch { return fail("远端 URL 格式不正确。"); }
  const host = parsed.hostname.toLowerCase();
  const loopback = host === "localhost" || host === "[::1]" || host === "::1" || /^127(?:\.(?:\d{1,3})){3}$/.test(host);
  if (!parsed.hostname || parsed.username || parsed.password || parsed.hash || parsed.protocol !== "https:" && !(allowLoopback && loopback && parsed.protocol === "http:")) fail(allowLoopback ? "导入 URL 需要 HTTPS 或本机回环 HTTP，且不能含用户信息或片段。" : "当前桥的自定义 URL 仅支持 HTTPS，且不能含用户信息或片段。");
  return value.trim();
}

export function connectorPairs(source: string, kind: "env" | "headers"): Record<string, string> {
  if (Buffer.byteLength(source, "utf8") > 512 * 1024) fail("键值输入超过当前编辑预算。");
  const pairs = new Map<string, string>();
  const names = new Set<string>();
  for (const [index, raw] of source.split(/\r?\n/).entries()) {
    if (!raw.trim()) continue;
    const split = raw.indexOf(kind === "env" ? "=" : ":");
    if (split < 1) fail(`第 ${index + 1} 行需要${kind === "env" ? " KEY=value" : " Name: value"}。`);
    const key = raw.slice(0, split).trim();
    const value = raw.slice(split + 1).trim();
    const identity = kind === "headers" ? key.toLowerCase() : key;
    if (!key || /[\u0000-\u0020\u007f]/.test(key) || kind === "headers" && !/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/.test(key)) fail(`第 ${index + 1} 行的名称不合法。`);
    if (/[\r\n]/.test(value)) fail(`第 ${index + 1} 行不能包含换行值。`);
    if (names.has(identity)) fail(`第 ${index + 1} 行有重复名称；请明确保留一项。`);
    names.add(identity); pairs.set(key, value);
  }
  return stringMap(Object.fromEntries(pairs), kind === "env" ? "环境变量" : "请求头");
}

export function customConnectorRequest(name: string, mode: ConnectorMode, target: string, pairs: string): ConnectorRequest {
  const title = name.trim(); const destination = target.trim();
  if (!bounded(title, 200)) fail("名称不能为空，且最多 200 UTF-8 字节。");
  if (!bounded(destination, 4096)) fail("启动命令或 URL 不能为空，且最多 4096 UTF-8 字节。");
  const values = connectorPairs(pairs, mode === "command" ? "env" : "headers");
  const body = { name: title, command: mode === "command" ? destination : null, url: mode === "url" ? remoteURL(destination, false) : null, env: mode === "command" ? values : {}, headers: mode === "url" ? values : {} };
  return { method: "installConnector", body: requestBudget(body), preview: [{ name: title, kind: mode, environment: mode === "command" ? Object.keys(values).length : 0, headers: mode === "url" ? Object.keys(values).length : 0 }] };
}

export function importConnectorRequest(config: string): ConnectorRequest {
  if (!bounded(config, 32_000)) fail("MCP JSON 不能为空，且最多 32000 UTF-8 字节。");
  let decoded: unknown;
  try { decoded = JSON.parse(config); } catch { return fail("MCP 配置不是有效 JSON；未向 Host 提交。"); }
  if (!record(decoded)) fail("MCP 配置最外层需要 JSON 对象。");
  const wrapper = ["mcpServers", "servers", "context_servers"].find(key => record(decoded[key]));
  let entries: [string, unknown][];
  if (wrapper) entries = Object.entries(decoded[wrapper] as Record<string, unknown>);
  else if (typeof decoded.command === "string" || typeof decoded.url === "string") entries = [[typeof decoded.name === "string" ? decoded.name : "Custom", decoded]];
  else entries = Object.entries(decoded).filter(([, entry]) => record(entry));
  if (!entries.length || entries.length > 100) fail("配置需要 1–100 个 MCP server；支持 mcpServers、servers、context_servers、无包装映射或单项。");
  const preview = entries.map(([name, value]): ConnectorPreview => {
    if (!bounded(name, 200) || !record(value)) fail("每个 MCP server 都需要有效名称和配置对象。");
    const urls = [value.url, value.serverUrl, value.httpUrl].filter(item => typeof item === "string" && item.trim());
    const command = typeof value.command === "string" && value.command.trim() ? value.command : null;
    if (urls.length > 1 || !!command === (urls.length > 0)) fail("每项配置必须明确且仅提供一个启动命令或 URL。");
    if (command && !bounded(command, 4096)) fail("导入命令超过 4096 UTF-8 字节或含 NUL。");
    if (urls.length) remoteURL(urls[0], true);
    if (command && value.args != null && (!Array.isArray(value.args) || value.args.length > 100 || value.args.some(argument => !bounded(argument, 4096, true)))) fail("args 需要字符串数组或 null，最多 100 项，每项最多 4096 UTF-8 字节。");
    const env = value.env === undefined ? {} : stringMap(value.env, "导入环境变量");
    const headers = value.headers === undefined ? {} : stringMap(value.headers, "导入请求头");
    return { name, kind: command ? "command" : "url", environment: Object.keys(env).length, headers: Object.keys(headers).length };
  });
  return { method: "importConnectors", body: requestBudget({ config }), preview };
}

function canonical(result: MutationResult, request: ConnectorRequest): boolean {
  if (!result.id || result.method !== request.method || object(result.evidence).kind !== "canonical") return false;
  const value = object(result.value);
  const rows = request.method === "installConnector" ? [value.connector] : value.items;
  if (!Array.isArray(rows) || rows.length !== request.preview.length) return false;
  const ids = new Set<string>(); const names: string[] = [];
  for (const row of rows) {
    const item = object(row);
    if (typeof item.id !== "string" || !item.id || ids.has(item.id) || typeof item.name !== "string") return false;
    ids.add(item.id); names.push(item.name);
  }
  return JSON.stringify(names.sort()) === JSON.stringify(request.preview.map(item => item.name).sort());
}

export class ConnectorInstaller {
  private ledger: Ledger;
  private listener: () => void;
  constructor(private client: FeatureClient, changed: () => void = () => {}) {
    let ledger = ledgers.get(client);
    if (!ledger) { ledger = { attempt: { state: "idle", id: "", message: "" }, listeners: new Set() }; ledgers.set(client, ledger); }
    this.ledger = ledger; this.listener = changed; ledger.listeners.add(changed);
  }
  state(): ConnectorAttempt { return { ...this.ledger.attempt }; }
  blocked(): boolean { return !this.client.online() || ["pending", "unknown"].includes(this.ledger.attempt.state); }
  dispose(): void { this.ledger.listeners.delete(this.listener); }
  private update(attempt: ConnectorAttempt) { this.ledger.attempt = attempt; for (const listener of this.ledger.listeners) listener(); }
  async submit(request: ConnectorRequest): Promise<boolean> {
    if (this.blocked()) return false;
    const captured = JSON.parse(JSON.stringify(request)) as ConnectorRequest;
    this.update({ state: "pending", id: "", message: "正在等待原安装请求的回执；不会重复提交。" });
    try {
      const result = await this.client.mutate(captured.method, captured.body, captured.method === "importConnectors" ? "导入 Connector" : "安装 Connector");
      if (result.outcome === "succeeded" && canonical(result, captured)) {
        this.update({ state: "succeeded", id: result.id, message: `Host 已确认保存 ${captured.preview.length} 个 Connector；连通性与登录状态尚未验收。` });
        return true;
      }
      if (result.outcome === "failed" || result.outcome === "notSent") {
        this.update({ state: result.outcome, id: result.id, message: result.outcome === "notSent" ? "Host 确认本次未提交；可以检查配置后重新操作。" : "Host 返回安装失败；请检查配置，没有自动重试。" });
      } else this.update({ state: "unknown", id: result.id, message: "原安装结果未确认；本机会话已封锁后续安装。关闭、重开或刷新均不会重发。" });
    } catch {
      this.update({ state: "unknown", id: "", message: "安装调用中断，结果未确认；本机会话已封锁后续安装，没有自动重试。" });
    }
    return false;
  }
}

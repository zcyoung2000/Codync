import { object, type FeatureClient, type JsonObject, type MutationResult } from "../contracts";
import { canonicalConnectorEdit } from "./source";

export type ExtensionAttempt = { state: "idle" | "pending" | MutationResult["outcome"]; target: string; message: string };
type Ledger = { attempt: ExtensionAttempt; listeners: Set<() => void> };
const ledgers = new WeakMap<FeatureClient, Ledger>();

export class ExtensionActions {
  private ledger: Ledger;
  constructor(private client: FeatureClient, private changed: () => void) {
    let ledger = ledgers.get(client);
    if (!ledger) { ledger = { attempt: { state: "idle", target: "", message: "" }, listeners: new Set() }; ledgers.set(client, ledger); }
    this.ledger = ledger; ledger.listeners.add(changed);
  }
  state(): ExtensionAttempt { return { ...this.ledger.attempt }; }
  blocked(): boolean { return !this.client.online() || ["pending", "unknown"].includes(this.ledger.attempt.state); }
  dispose(): void { this.ledger.listeners.delete(this.changed); }
  private update(attempt: ExtensionAttempt) { this.ledger.attempt = attempt; for (const listener of this.ledger.listeners) listener(); }
  private async run(id: string, perform: () => Promise<MutationResult>, edit = false): Promise<boolean> {
    if (this.blocked()) return false;
    this.update({ state: "pending", target: id, message: "正在等待原扩展请求，不会重复提交。" });
    let result: MutationResult;
    try { result = await perform(); } catch { result = { id: "", outcome: "unknown", message: "原扩展请求中断，结果未知；未自动重试。" }; }
    const valid = result.outcome !== "succeeded" || (edit ? result.method === "updateConnector" && object(result.target).id === id && canonicalConnectorEdit(result.value, result.evidence, id) : object(result.evidence).kind === "accepted");
    this.update({ state: valid ? result.outcome : "unknown", target: id, message: valid ? edit && result.outcome === "succeeded" ? "Host 已确认保存原 Connector 配置；不代表已登录。" : result.message : "原目标或 canonical 结果未确认，已封锁后续扩展操作。" });
    return valid && result.outcome === "succeeded";
  }
  edit(body: JsonObject): Promise<boolean> {
    const captured = JSON.parse(JSON.stringify(body)) as JsonObject;
    return this.run(String(captured.id), () => this.client.mutate("updateConnector", captured, "保存 Connector 配置"), true);
  }
  signIn(id: string, consume: (value: JsonObject) => boolean): Promise<boolean> {
    if (!this.client.connectorOauth) return Promise.resolve(false);
    return this.run(id, () => this.client.connectorOauth!(id, consume));
  }
}

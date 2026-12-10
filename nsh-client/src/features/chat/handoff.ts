import { object, type JsonObject } from "../contracts";

export type TransferNotice = {
  kind: "handoff";
  status: "draft" | "sent" | "kept";
  text: string;
} | {
  kind: "agentSwitch";
  title: string;
  from: string;
  to: string;
  carried: string | null;
};

const switchStates: Record<string, string> = {
  pending: "上下文转交待处理",
  handedOff: "上下文已交接",
  switched: "已切换 Agent",
};

export function transferNotice(data: JsonObject): TransferNotice | null {
  const handoff = object(data.handoff);
  if (["draft", "sent", "kept"].includes(String(handoff.status)) && typeof handoff.text === "string") {
    return { kind: "handoff", status: handoff.status as "draft" | "sent" | "kept", text: handoff.text };
  }

  const change = object(data.agentSwitch);
  if (typeof change.from !== "string" || typeof change.to !== "string" || typeof change.back !== "boolean") return null;
  if (change.resumed === true) return {
    kind: "agentSwitch", title: "已恢复原会话", from: typeof change.fromName === "string" ? change.fromName : change.from,
    to: typeof change.toName === "string" ? change.toName : change.to, carried: null,
  };
  const manual = change.manual === true;
  const state = typeof change.state === "string" ? changeStates(change.state) : null;
  return {
    kind: "agentSwitch",
    title: manual ? state ?? "Agent 已切换" : stringOr(data.text, "Agent 已切换"),
    from: typeof change.fromName === "string" ? change.fromName : change.from,
    to: typeof change.toName === "string" ? change.toName : change.to,
    carried: typeof change.carried === "string" ? change.carried : null,
  };
}

function changeStates(state: string): string | null {
  return switchStates[state] ?? null;
}

function stringOr(value: unknown, fallback: string): string {
  return typeof value === "string" && value.length ? value : fallback;
}

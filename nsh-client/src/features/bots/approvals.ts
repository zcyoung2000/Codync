import { object, string, type JsonObject } from "../contracts";

type ApprovalChoice = { id: string; label: string; note: string | null; detail: string };

const asks = "Agent 仍需确认的请求会以审批卡片交给你。";
const ask: ApprovalChoice = { id: "ask", label: "询问我", note: null, detail: "Agent 每次请求批准时，你都会收到审批卡片和通知。" };
const approve: ApprovalChoice = { id: "approve", label: "自动批准", note: null, detail: "工具请求会自动批准。Agent 自身的设置（例如 Claude Code 的权限规则）仍然适用。" };

export function botApprovals(draft: JsonObject, catalog: JsonObject | null): { choices: ApprovalChoice[]; selected: ApprovalChoice } {
  const modes = catalog?.modes;
  const choices: ApprovalChoice[] = !Array.isArray(modes)
    ? [{ id: "mode:auto", label: "Auto", note: null, detail: "Agent 判断哪些操作安全，其余操作会询问你。" }, ask]
    : modes.length === 0 ? [ask] : modes.map(object).filter(mode => !!string(mode.id)).map(mode => ({
      id: `mode:${string(mode.id)}`, label: string(mode.name, string(mode.id)), note: string(mode.description) || null, detail: asks,
    }));
  choices.push(approve);
  const mode = string(draft.mode) || null;
  const unlisted: ApprovalChoice = mode && mode !== "auto" ? { id: `mode:${mode}`, label: mode, note: null, detail: asks } : ask;
  let selected = draft.permission === "auto" ? approve : choices.find(choice => choice.id === (mode ? `mode:${mode}` : "ask"))
    ?? choices.find(choice => choice.id === unlisted.id);
  if (!selected) {
    selected = unlisted;
    choices.splice(choices.length - 1, 0, selected);
  }
  return { choices, selected };
}

export function withBotApproval(draft: JsonObject, id: string): JsonObject {
  if (id === "approve") return { ...draft, permission: "auto", mode: null };
  if (id === "ask") return { ...draft, permission: "ask", mode: null };
  if (id.startsWith("mode:") && id.length > "mode:".length) return { ...draft, permission: "ask", mode: id.slice("mode:".length) };
  return draft;
}

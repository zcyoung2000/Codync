import { array, object, string, type JsonObject } from "../contracts";
import { workflowDrawingProblem } from "./drawing";

export const WORKFLOW_NODE_KINDS = ["trigger", "prompt", "agent", "condition", "approval", "output", "text", "note", "shape"] as const;
export type WorkflowNodeKind = typeof WORKFLOW_NODE_KINDS[number];

const allowedFields: Record<WorkflowNodeKind, readonly string[]> = {
  trigger: ["trigger", "timezone"], prompt: ["text"], agent: ["botId", "task"], condition: ["op", "value"],
  approval: ["question"], output: ["target", "botId"], text: ["text", "font", "align", "bold"], note: ["text", "tone"], shape: ["shape", "text", "fill"],
};
const tones = ["yellow", "green", "blue", "violet", "orange", "gray"];
const isKind = (kind: string): kind is WorkflowNodeKind => (WORKFLOW_NODE_KINDS as readonly string[]).includes(kind);
const hasInput = (kind: string) => ["agent", "condition", "approval", "output"].includes(kind);
const hasOutput = (kind: string) => ["trigger", "prompt", "agent", "condition", "approval"].includes(kind);
const annotation = (kind: string) => ["text", "note", "shape"].includes(kind);
const objectValue = (value: unknown) => value !== null && typeof value === "object" && !Array.isArray(value);
const cloneJson = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

export function makeWorkflowNode(kind: string, at: { x: number; y: number }, id: string = crypto.randomUUID()): JsonObject {
  if (!isKind(kind)) throw new Error("此节点类型尚不支持编辑。");
  const fields: JsonObject = {};
  if (kind === "trigger") fields.trigger = "manual";
  if (["prompt", "text", "note", "shape"].includes(kind)) fields.text = "";
  if (kind === "agent") { fields.botId = ""; fields.task = ""; }
  if (kind === "condition") { fields.op = "contains"; fields.value = ""; }
  if (kind === "approval") fields.question = "";
  if (kind === "output") fields.target = "notify";
  if (kind === "text") { fields.font = 16; fields.align = "leading"; fields.bold = false; }
  if (kind === "note") fields.tone = "yellow";
  if (kind === "shape") { fields.shape = "rectangle"; fields.fill = "gray"; }
  return { id, kind, at: { ...at }, locked: false, fields, schedule: null };
}

export function copyWorkflowTitle(title: string): string {
  const next = `Copy of ${title}`.trim();
  return (next.length > 160 ? next.slice(0, 160).trim() : next) || "Workflow";
}

export function cloneWorkflowGraphWithNewIds(graph: JsonObject, makeId: () => string = () => crypto.randomUUID()): JsonObject {
  const nodes = array(graph.nodes).map(object);
  const edges = array(graph.edges).map(object);
  const strokes = array(graph.strokes).map(object);
  const nodeIds = new Map(nodes.map(node => [string(node.id), makeId()]));
  const copiedNodes = nodes.map(node => ({ ...cloneJson(node), id: nodeIds.get(string(node.id))! }));
  const copiedEdges = edges.map(edge => {
    const from = nodeIds.get(string(edge.from)) ?? string(edge.from);
    const to = nodeIds.get(string(edge.to)) ?? string(edge.to);
    const branch = string(edge.branch);
    const order = string(edge.id).endsWith(":order");
    const port = order ? "order" : "text";
    return { ...edge, id: branch ? `${from}.${branch}>${to}:${port}` : `${from}>${to}:${port}`, from, to };
  });
  const copiedStrokes = strokes.map(stroke => ({ ...cloneJson(stroke), id: makeId() }));
  return { ...cloneJson(graph), nodes: copiedNodes, edges: copiedEdges, strokes: copiedStrokes };
}

export function workflowNodeTitle(node: JsonObject): string {
  const fields = object(node.fields);
  const firstLine = (value: unknown) => string(value).trim().split("\n")[0]?.trim().slice(0, 120) || "";
  if (node.kind === "trigger") return fields.trigger === "schedule" ? "排程" : fields.trigger === "webhook" ? "Webhook" : "手动触发";
  if (node.kind === "prompt") return firstLine(fields.text) || "Prompt";
  if (node.kind === "agent") return string(fields.botId) || "Agent";
  if (node.kind === "approval") return firstLine(fields.question) || "Approval";
  if (node.kind === "condition") return "Condition";
  if (node.kind === "output") return fields.target === "chat" ? string(fields.botId) || "Chat output" : "Notification";
  return firstLine(fields.text) || string(node.kind, "节点");
}

export function workflowTriggerChange(node: JsonObject, trigger: string, change: JsonObject = {}): JsonObject {
  const fields = object(node.fields);
  if (trigger !== "schedule") return { fields: { ...fields, trigger, timezone: "" }, schedule: null };
  const existing = object(node.schedule);
  const schedule: JsonObject = { type: "cron", expression: string(existing.expression, "0 9 * * *"), timeZone: string(existing.timeZone, "UTC"), ...change };
  return { fields: { ...fields, trigger, timezone: schedule.timeZone ?? "UTC" }, schedule };
}

function edgeProblem(graph: JsonObject, fromId: string, toId: string, branch: string | null, ordered: boolean): string | null {
  const nodes = array(graph.nodes).map(object);
  const from = nodes.find(node => node.id === fromId);
  const to = nodes.find(node => node.id === toId);
  if (!from || !to) return "连线的节点不在当前工作流中。";
  if (fromId === toId) return "节点不能连接自身。";
  if (annotation(string(from.kind)) || annotation(string(to.kind))) return "文字、便签和形状不能连接执行步骤。";
  if ((!hasOutput(string(from.kind)) && !(ordered && from.kind === "output")) || !hasInput(string(to.kind))) return "此起点和终点没有可连接的文本端口。";
  if (from.kind === "condition" && !["yes", "no"].includes(branch ?? "")) return "条件连线需要选择 Yes 或 No。";
  if (from.kind !== "condition" && branch !== null) return "只有条件节点可指定 Yes 或 No 分支。";
  return null;
}

export function workflowConnectionProblem(graph: JsonObject, fromId: string, toId: string, branch: string | null): string | null {
  const invalid = edgeProblem(graph, fromId, toId, branch, false);
  if (invalid) return invalid;
  const edges = array(graph.edges).map(object);
  if (edges.length >= 400) return "工作流最多 400 条连线。";
  if (edges.some(edge => edge.from === fromId && edge.to === toId && (edge.branch ?? null) === branch)) return "这两个节点已经连接。";
  const from = array(graph.nodes).map(object).find(node => node.id === fromId);
  if (from?.kind === "condition" && edges.some(edge => edge.from === fromId && edge.branch === branch)) return "这个条件分支已经有连线。";
  return null;
}

export function connectWorkflowNodes(graph: JsonObject, from: string, to: string, branch: string | null): JsonObject {
  const problem = workflowConnectionProblem(graph, from, to, branch);
  if (problem) throw new Error(problem);
  return { ...graph, edges: [...array(graph.edges), { id: `${from}${branch ? `.${branch}` : ""}>${to}:text`, from, to, type: "text", branch }] };
}

export function workflowGraphProblem(graph: JsonObject): string | null {
  if (!Array.isArray(graph.nodes) || !Array.isArray(graph.edges) || !Array.isArray(graph.strokes)) return "工作流需要 nodes、edges 和 strokes 列表。";
  if (new TextEncoder().encode(JSON.stringify(graph)).length > 1024 * 1024 || graph.nodes.length > 200 || graph.edges.length > 400 || graph.strokes.length > 500) return "工作流超过 Host 的图大小或数量限制。";
  const nodeIds = new Set<string>();
  for (const raw of graph.nodes) {
    const node = object(raw); const kind = string(node.kind); const id = string(node.id); const fields = object(node.fields);
    if (!id || nodeIds.has(id)) return "节点编号缺失或重复。";
    nodeIds.add(id);
    if (!isKind(kind)) return "此工作流包含尚不支持的节点类型；原数据保留。";
    if (!objectValue(node.fields) || Object.keys(fields).length > 32) return "节点设置需要对象，且最多 32 项。";
    for (const [key, value] of Object.entries(fields)) {
      if (new TextEncoder().encode(key).length > 64 || !allowedFields[kind].includes(key)) return `节点 ${id} 包含不支持的字段 ${key}；原数据保留，请核对。`;
      if (value !== null && !["string", "number", "boolean"].includes(typeof value) || typeof value === "number" && !Number.isFinite(value)) return "节点字段只能是有限数字、文字、布尔或 null。";
      if (typeof value === "string" && [...value].length > 20_000) return "单项节点文字最多 20000 个字符。";
    }
    if (kind === "trigger") {
      if (!["manual", "schedule", "webhook"].includes(string(fields.trigger))) return "请选择工作流触发方式。";
      if (fields.trigger === "schedule") {
        const schedule = object(node.schedule);
        if (schedule.type !== "cron" || !string(schedule.expression).trim() || !string(schedule.timeZone) || fields.timezone !== schedule.timeZone) return "排程需要 Cron 表达式，且节点时区须与排程一致。";
      } else if (node.schedule != null) return "只有排程触发器可以携带排程。";
    }
    if (kind === "condition" && !["contains", "equals", "regex", "empty"].includes(string(fields.op))) return "请选择条件匹配方式。";
    if (kind === "output" && (!["notify", "chat"].includes(string(fields.target)) || fields.target === "chat" && !string(fields.botId).trim())) return "请选择输出位置；聊天输出需要 Bot。";
    if (kind === "text" && (fields.font !== undefined && (typeof fields.font !== "number" || fields.font < 8 || fields.font > 96) || fields.align !== undefined && !["leading", "center", "trailing"].includes(string(fields.align)) || fields.bold !== undefined && typeof fields.bold !== "boolean")) return "文字字号应为 8–96，并使用有效对齐和粗体设置。";
    if (kind === "shape" && !["rectangle", "ellipse", "diamond", "triangle"].includes(string(fields.shape))) return "请选择支持的形状。";
    const tone = kind === "note" ? fields.tone : kind === "shape" ? fields.fill : undefined;
    if (tone !== undefined && !tones.includes(string(tone))) return "请选择支持的节点色调。";
  }
  const edgeIds = new Set<string>(); const pairs = new Set<string>(); const branches = new Set<string>();
  for (const raw of graph.edges) {
    const edge = object(raw); const id = string(edge.id); const branch = edge.branch == null ? null : string(edge.branch);
    if (!id || edgeIds.has(id)) return "连线编号缺失或重复。";
    edgeIds.add(id);
    if (edge.type !== "text") return "此工作流包含不支持的连线类型。";
    const invalid = edgeProblem(graph, string(edge.from), string(edge.to), branch, id.endsWith(":order"));
    if (invalid) return invalid;
    const pair = JSON.stringify([edge.from, edge.to, branch]);
    if (pairs.has(pair)) return "这两个节点已经连接。";
    pairs.add(pair);
    if (branch !== null) {
      const key = JSON.stringify([edge.from, branch]);
      if (branches.has(key)) return "这个条件分支已经有连线。";
      branches.add(key);
    }
  }
  return workflowDrawingProblem(graph);
}

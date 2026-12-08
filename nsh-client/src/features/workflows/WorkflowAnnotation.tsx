import { Canvas, Text, token, View } from "nsh";
import { number, object, string, type JsonObject } from "../contracts";
import { workflowNodeSize, workflowNodeWidth } from "./node-size";

const colors: Record<string, { background: string; foreground: string }> = {
  yellow: { background: "#ff9800", foreground: "#1c1c1e" }, green: { background: "#00c972", foreground: "#1c1c1e" },
  blue: { background: "#1084fe", foreground: "#ffffff" }, violet: { background: "#9159fe", foreground: "#ffffff" },
  orange: { background: "#ff6700", foreground: "#ffffff" }, gray: { background: "#777777", foreground: "#ffffff" },
};

export const isWorkflowAnnotation = (kind: unknown) => ["text", "note", "shape"].includes(string(kind));

export function workflowAnnotationStyle(node: JsonObject) {
  const fields = object(node.fields);
  const tone = colors[string(node.kind === "note" ? fields.tone : fields.fill, node.kind === "note" ? "yellow" : "gray")] ?? colors[node.kind === "note" ? "yellow" : "gray"];
  return {
    height: node.kind === "text" ? undefined : number(workflowNodeSize(node, workflowNodeWidth(node)).height),
    color: node.kind === "text" ? undefined : tone.foreground,
    background: tone.background,
    fontSize: node.kind === "text" ? Math.min(96, Math.max(8, number(fields.font, 16))) : 16,
    fontWeight: node.kind === "text" && fields.bold === true ? "bold" as const : "normal" as const,
    textAlign: node.kind === "text" && fields.align === "center" ? "center" as const : node.kind === "text" && fields.align === "trailing" ? "right" as const : "left" as const,
  };
}

export function WorkflowAnnotation(props: { node: JsonObject }) {
  const fields = () => object(props.node.fields);
  const presentation = () => workflowAnnotationStyle(props.node);
  const shape = () => string(fields().shape, "rectangle");
  return <View testID={`workflow-annotation-${string(props.node.id)}`} style={{ height: presentation().height, minHeight: 24, overflow: "hidden", borderRadius: props.node.kind === "note" ? 12 : 0, backgroundColor: props.node.kind === "note" ? presentation().background : undefined }}>
    <If when={props.node.kind === "shape"}><Canvas class="absolute inset-0" style={{ pointerEvents: "none" }} draw={(context, size) => {
      const left = 2; const top = 2; const width = Math.max(0, size.width - 4); const height = Math.max(0, size.height - 4);
      context.fillStyle = presentation().background; context.strokeStyle = token("border"); context.lineWidth = 1;
      context.beginPath();
      if (shape() === "ellipse") context.ellipse(size.width / 2, size.height / 2, width / 2, height / 2, 0, 0, Math.PI * 2);
      else if (shape() === "diamond") { context.moveTo(size.width / 2, top); context.lineTo(left + width, size.height / 2); context.lineTo(size.width / 2, top + height); context.lineTo(left, size.height / 2); context.closePath(); }
      else if (shape() === "triangle") { context.moveTo(size.width / 2, top); context.lineTo(left + width, top + height); context.lineTo(left, top + height); context.closePath(); }
      else context.rect(left, top, width, height);
      context.fill(); context.stroke();
    }} /></If>
    <View testID={`workflow-annotation-content-${string(props.node.id)}`} class="flex-1 min-h-0 p-3 justify-center"
      style={{ marginHorizontal: props.node.kind === "shape" && shape() !== "rectangle" ? workflowNodeWidth(props.node) * 0.25 : 0, marginTop: props.node.kind === "shape" && shape() === "triangle" ? (presentation().height ?? 0) * 0.45 : props.node.kind === "shape" && shape() !== "rectangle" ? (presentation().height ?? 0) * 0.25 : 0, marginBottom: props.node.kind === "shape" && shape() !== "rectangle" ? (presentation().height ?? 0) * 0.2 : 0 }}>
      <Text testID={`workflow-annotation-text-${string(props.node.id)}`} style={{ fontSize: presentation().fontSize, fontWeight: presentation().fontWeight, textAlign: presentation().textAlign, color: presentation().color ?? token("foreground") }}>{string(fields().text) || (props.node.kind === "text" ? "文字" : props.node.kind === "note" ? "便签" : "形状")}</Text>
    </View>
  </View>;
}

import type { JsonObject } from "../../src/features/contracts";

export const graph: JsonObject = {
  nodes: [
    { id: "review", kind: "prompt", at: { x: -240, y: -120 }, locked: false, fields: { title: "Review", text: "Review the release and keep the graph unchanged while navigating." } },
    { id: "approval", kind: "approval", at: { x: 520, y: 160 }, locked: true, fields: { title: "Approval", question: "Confirm the release notes." } },
    { id: "publish", kind: "output", at: { x: 1120, y: 420 }, locked: false, fields: { title: "Publish", text: "Only an explicit graph edit changes the draft." } },
  ],
  edges: [{ id: "review-approval", from: "review", to: "approval", type: "text" }, { id: "approval-publish", from: "approval", to: "publish", type: "text" }],
  strokes: [],
};

export const copy = <Value,>(value: Value): Value => JSON.parse(JSON.stringify(value));

import { expect, test } from "nsh/test";
import { transferNotice } from "../../src/features/chat/handoff";

test("handoff cards expose only recognized status and string carry text", () => {
  expect(transferNotice({ handoff: { status: "draft", text: "Carry this context", reason: "full" } })).toEqual({
    kind: "handoff", status: "draft", text: "Carry this context",
  });
  expect(transferNotice({ handoff: { status: "sending", text: "unknown state" } })).toBe(null);
  expect(transferNotice({ handoff: { status: "sent", text: 3 } })).toBe(null);
});

test("agent switches preserve official labels, identity names and carried text", () => {
  expect(transferNotice({ text: "Fallback used", agentSwitch: {
    from: "claude", to: "codex", back: false, reason: null, resetsAt: null, carried: "Prior context",
    manual: true, state: "handedOff", fromName: "Claude Work", toName: "Codex",
  } })).toEqual({
    kind: "agentSwitch", title: "上下文已交接", from: "Claude Work", to: "Codex", carried: "Prior context",
  });
  expect(transferNotice({ agentSwitch: { from: "a", to: "b", back: false, resumed: true } })).toEqual({
    kind: "agentSwitch", title: "已恢复原会话", from: "a", to: "b", carried: null,
  });
  expect(transferNotice({ agentSwitch: { from: "a", to: "b" } })).toBe(null);
});

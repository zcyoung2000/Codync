import { expect, test } from "nsh/test";
import { object } from "../../src/features/contracts";
import { botApprovals, withBotApproval } from "../../src/features/bots/approvals";

const catalog = object({ modes: [{ id: "auto", name: "Auto review", description: "Ask for unsafe actions" }, { id: "read-only", name: "Read-only" }] });

test("Bot approvals use advertised modes and distinguish agent Auto from automatic approval", () => {
  const draft = object({ name: "Bot", permission: "ask", mode: "auto" });
  const result = botApprovals(draft, catalog);
  expect(result.choices.map(choice => choice.id)).toEqual(["mode:auto", "mode:read-only", "approve"]);
  expect(result.selected.label).toBe("Auto review");
  expect(result.selected.note).toBe("Ask for unsafe actions");
  expect(withBotApproval(draft, "mode:read-only")).toEqual({ name: "Bot", permission: "ask", mode: "read-only" });
  const automatic = withBotApproval(draft, "approve");
  expect(automatic).toEqual({ name: "Bot", permission: "auto", mode: null });
  expect(botApprovals(automatic, catalog).selected.id).toBe("approve");
  expect(withBotApproval(automatic, "ask")).toEqual({ name: "Bot", permission: "ask", mode: null });
});

test("Bot approvals retain unlisted modes instead of labelling them as Ask me", () => {
  const draft = object({ permission: "ask", mode: "bypassPermissions" });
  for (const modes of [catalog, null, { modes: [] }]) {
    const result = botApprovals(draft, modes === null ? null : object(modes));
    expect(result.selected.id).toBe("mode:bypassPermissions");
    expect(result.selected.label).toBe("bypassPermissions");
    expect(result.choices[result.choices.length - 2].id).toBe("mode:bypassPermissions");
  }
  expect(botApprovals(object({ permission: "ask", mode: null }), catalog).choices.map(choice => choice.id))
    .toEqual(["mode:auto", "mode:read-only", "ask", "approve"]);
});

test("Bot approvals distinguish a missing catalog from an agent without modes without changing its draft", () => {
  const draft = object({ permission: "ask", mode: "auto" });
  for (const missing of [null, {}, { modes: null }]) {
    const result = botApprovals(draft, missing === null ? null : object(missing));
    expect(result.choices.map(choice => choice.id)).toEqual(["mode:auto", "ask", "approve"]);
    expect(result.selected.id).toBe("mode:auto");
  }
  const plain = botApprovals(draft, object({ modes: [] }));
  expect(plain.choices.map(choice => choice.id)).toEqual(["ask", "approve"]);
  expect(plain.selected.id).toBe("ask");
  expect(draft).toEqual({ permission: "ask", mode: "auto" });
});

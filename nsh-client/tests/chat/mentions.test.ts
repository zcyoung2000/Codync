import { expect, test } from "nsh/test";
import { mentionMenuAction, mentionSuggestions, returnMentions, withMention } from "../../src/features/chat/mentions";

const members = [{ id: "ada", name: "Ada Lovelace" }, { id: "alan", name: "Alan Turing" }];

test("group mentions filter only the trailing standalone at-name and use full names", () => {
  expect(mentionSuggestions("@", members).map(member => member.id)).toEqual(["ada", "alan"]);
  expect(mentionSuggestions("问一下 @al", members).map(member => member.id)).toEqual(["alan"]);
  expect(mentionSuggestions("email@al", members)).toEqual([]);
  expect(mentionSuggestions("@Ada Lovelace ", members)).toEqual([]);
  expect(mentionSuggestions("@all", members)).toEqual([]);
  expect(mentionSuggestions(`@${"a".repeat(25)}`, members)).toEqual([]);
});

test("choosing a mention replaces only its active suffix and leaves room-wide mentions sendable", () => {
  expect(withMention("先问 email@home 再问 @al", members[1]!)).toBe("先问 email@home 再问 @Alan Turing ");
  expect(returnMentions("@al")).toBe(true);
  expect(returnMentions("@all")).toBe(false);
  expect(returnMentions("thanks @EVERYONE ")).toBe(false);
});

test("mention keyboard handling is focus, caret, composition and modifier gated", () => {
  const modifiers = { shift: false, alt: false, control: false, platform: false };
  const state = { focused: true, composing: false, caretAtEnd: true, visible: true, returnPicks: true };
  expect(mentionMenuAction("ArrowDown", modifiers, state)).toBe("down");
  expect(mentionMenuAction("ArrowUp", modifiers, state)).toBe("up");
  expect(mentionMenuAction("Tab", modifiers, state)).toBe("pick");
  expect(mentionMenuAction("Enter", modifiers, state)).toBe("pick");
  expect(mentionMenuAction("Escape", modifiers, { ...state, caretAtEnd: false })).toBe("dismiss");
  expect(mentionMenuAction("ArrowDown", modifiers, { ...state, focused: false })).toBe(null);
  expect(mentionMenuAction("ArrowDown", modifiers, { ...state, composing: true })).toBe(null);
  expect(mentionMenuAction("ArrowDown", modifiers, { ...state, caretAtEnd: false })).toBe(null);
  expect(mentionMenuAction("Tab", { ...modifiers, shift: true }, state)).toBe(null);
  expect(mentionMenuAction("Enter", modifiers, { ...state, returnPicks: false })).toBe(null);
});

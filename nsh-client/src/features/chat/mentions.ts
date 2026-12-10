export interface MentionMember {
  id: string;
  name: string;
  description?: string;
  avatarColor?: string;
  avatarShape?: string;
}

export type MentionMenuAction = "up" | "down" | "pick" | "dismiss";

export function mentionMenuAction(key: string, modifiers: { shift: boolean; alt: boolean; control: boolean; platform: boolean }, state: {
  focused: boolean;
  composing: boolean;
  caretAtEnd: boolean;
  visible: boolean;
  returnPicks: boolean;
}): MentionMenuAction | null {
  if (!state.visible || !state.focused || state.composing || modifiers.alt || modifiers.control || modifiers.platform) return null;
  if (key === "Escape") return "dismiss";
  if (!state.caretAtEnd) return null;
  if (key === "ArrowDown") return "down";
  if (key === "ArrowUp") return "up";
  if (key === "Tab" && !modifiers.shift) return "pick";
  if (key === "Enter" && !modifiers.shift && state.returnPicks) return "pick";
  return null;
}

function mentionQuery(draft: string, members: readonly MentionMember[]): string | null {
  const at = draft.lastIndexOf("@");
  if (at < 0 || at > 0 && !/\s/.test(draft[at - 1]!)) return null;
  const query = draft.slice(at + 1).toLowerCase();
  if (/^\s|\n/.test(query) || query.length > 24) return null;
  return members.some(member => query === `${member.name.toLowerCase()} `) ? null : query;
}

export function mentionSuggestions(draft: string, members: readonly MentionMember[]): MentionMember[] {
  const query = mentionQuery(draft, members);
  return query === null ? [] : members.filter(member => member.name.toLowerCase().includes(query));
}

export function withMention(draft: string, member: MentionMember): string {
  return `${draft.slice(0, draft.lastIndexOf("@"))}@${member.name} `;
}

export function returnMentions(draft: string): boolean {
  return !/(^|\s)@(all|everyone)\s*$/i.test(draft);
}

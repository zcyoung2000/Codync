export interface MentionMember {
  id: string;
  name: string;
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

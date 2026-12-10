import { array, object, string, type JsonObject } from "../contracts";

export type SlashCommand = { name: string; description: string; hint?: string; skillId?: string };

export function installedSkills(value: unknown): { id: string; name: string; description: string }[] {
  const rows = object(value);
  if (!Array.isArray(rows.items)) return [];
  const skills: { id: string; name: string; description: string }[] = [];
  for (const item of array(rows.items)) {
    if (item === null || typeof item !== "object" || Array.isArray(item)) return [];
    const row = object(item);
    if (typeof row.id !== "string" || typeof row.name !== "string" || typeof row.description !== "string") return [];
    skills.push({ id: row.id, name: row.name, description: row.description });
  }
  return skills;
}

export function projectAgentCommands(config: JsonObject): SlashCommand[] {
  if (config.kind === "group" || config.agentCommands === undefined) return [];
  if (!Array.isArray(config.agentCommands)) return [];
  const commands: SlashCommand[] = [];
  for (const value of config.agentCommands) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) return [];
    const row = object(value);
    if (typeof row.name !== "string" || typeof row.description !== "string"
      || row.hint !== undefined && typeof row.hint !== "string") return [];
    commands.push({ name: row.name, description: row.description, ...(row.hint === undefined ? {} : { hint: row.hint }) });
  }
  return commands;
}

export function slashQuery(draft: string): string | null {
  const match = /^\/(\S*)$/.exec(draft);
  return match ? match[1]! : null;
}

export function slashSuggestions(config: JsonObject, draft: string, skills: readonly { id: string; name: string; description: string }[] = [], members: readonly { id: string; skills?: readonly string[] }[] = []): SlashCommand[] {
  const query = slashQuery(draft);
  if (query === null) return [];
  const needle = query.toLowerCase();
  let enabled: string[];
  if (config.kind === "group") {
    if (!Array.isArray(config.members) || !config.members.every(value => typeof value === "string" && value.length > 0)) return [];
    const memberIds = config.members as string[];
    if (new Set(memberIds).size !== memberIds.length) return [];
    const resolved = memberIds.map(id => {
      const matches = members.filter(member => member.id === id);
      return matches.length === 1 ? matches[0] : undefined;
    });
    if (resolved.some(member => !member || !member.skills || !member.skills.every(skill => typeof skill === "string"))) return [];
    enabled = resolved.flatMap(member => [...member!.skills!]);
  } else {
    enabled = Array.isArray(config.skills) && config.skills.every(value => typeof value === "string") ? config.skills as string[] : [];
  }
  const skillCommands = skills.filter(skill => enabled.includes(skill.id)
    && (skill.id.toLowerCase().includes(needle) || skill.name.toLowerCase().includes(needle)))
    .map(skill => ({ name: skill.id, description: skill.description, skillId: skill.id }));
  return [...(config.kind === "group" ? [] : projectAgentCommands(config).filter(command => command.name.toLowerCase().includes(needle))), ...skillCommands];
}

export function withSlashCommand(draft: string, command: SlashCommand): string | null {
  return slashQuery(draft) === null ? null : `/${command.skillId ?? command.name} `;
}

export function slashCommandReturnPicks(command: SlashCommand, draft: string): boolean {
  return draft !== `/${command.name}`;
}

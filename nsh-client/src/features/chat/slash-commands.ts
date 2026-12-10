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

export function slashSuggestions(config: JsonObject, draft: string, skills: readonly { id: string; name: string; description: string }[] = []): SlashCommand[] {
  const query = slashQuery(draft);
  if (query === null || config.kind === "group") return [];
  const needle = query.toLowerCase();
  const enabled = new Set(array(config.skills).filter((value): value is string => typeof value === "string"));
  const skillCommands = skills.filter(skill => enabled.has(skill.id)
    && (skill.id.toLowerCase().includes(needle) || skill.name.toLowerCase().includes(needle)))
    .map(skill => ({ name: skill.id, description: skill.description, skillId: skill.id }));
  return [...projectAgentCommands(config).filter(command => command.name.toLowerCase().includes(needle)), ...skillCommands];
}

export function withSlashCommand(draft: string, command: SlashCommand): string | null {
  return slashQuery(draft) === null ? null : `/${command.skillId ?? command.name} `;
}

export function slashCommandReturnPicks(command: SlashCommand, draft: string): boolean {
  return draft !== `/${command.name}`;
}

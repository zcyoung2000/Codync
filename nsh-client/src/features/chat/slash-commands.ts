import { object, type JsonObject } from "../contracts";

export type AgentCommand = { name: string; description: string; hint?: string };

export function projectAgentCommands(config: JsonObject): AgentCommand[] {
  if (config.kind === "group" || config.agentCommands === undefined) return [];
  if (!Array.isArray(config.agentCommands)) return [];
  const commands: AgentCommand[] = [];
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

export function slashSuggestions(config: JsonObject, draft: string): AgentCommand[] {
  const query = slashQuery(draft);
  if (query === null || config.kind === "group") return [];
  const needle = query.toLowerCase();
  return projectAgentCommands(config).filter(command => command.name.toLowerCase().includes(needle));
}

export function withSlashCommand(draft: string, command: AgentCommand): string | null {
  return slashQuery(draft) === null ? null : `/${command.name} `;
}

export function slashCommandReturnPicks(command: AgentCommand, draft: string): boolean {
  return draft !== `/${command.name}`;
}

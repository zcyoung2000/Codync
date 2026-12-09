import type { JsonObject } from "../contracts";

export function botProjects(draft: JsonObject): string[] | null {
  return Array.isArray(draft.projects) && draft.projects.every(path => typeof path === "string") ? draft.projects as string[] : null;
}

export function withDefaultBotProject(draft: JsonObject, path: string): JsonObject {
  const projects = botProjects(draft);
  if (!projects?.includes(path) || projects[0] === path) return draft;
  return { ...draft, projects: [path, ...projects.filter(project => project !== path)] };
}

export function withoutBotProject(draft: JsonObject, path: string): JsonObject {
  const projects = botProjects(draft);
  if (!projects?.includes(path)) return draft;
  return { ...draft, projects: projects.filter(project => project !== path) };
}

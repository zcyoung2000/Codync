import { expect, test } from "nsh/test";
import type { JsonObject } from "../../src/features/contracts";
import { botProjects, withDefaultBotProject, withoutBotProject } from "../../src/features/bots/projects";

test("Project actions keep the default first and preserve unrelated saved settings", () => {
  const draft = { projects: ["/a", "/b", "/c"], cwd: "/home/bot", sharedFolders: { "/b": ["node_modules"] }, worktreeMode: "always" };
  const reordered = withDefaultBotProject(draft, "/c");
  expect(reordered).toEqual({ ...draft, projects: ["/c", "/a", "/b"] });
  expect(withoutBotProject(reordered, "/b")).toEqual({ ...draft, projects: ["/c", "/a"] });
  expect(draft.projects).toEqual(["/a", "/b", "/c"]);
  expect(withoutBotProject({ projects: ["/a"] }, "/a")).toEqual({ projects: [] });
});

test("Project actions do not invent paths or interpret missing lists as empty saved lists", () => {
  const drafts: JsonObject[] = [{}, { projects: null }, { projects: ["/a", 1] }];
  for (const draft of drafts) {
    expect(botProjects(draft)).toBe(null);
    expect(withDefaultBotProject(draft, "/a")).toBe(draft);
    expect(withoutBotProject(draft, "/a")).toBe(draft);
  }
  const draft = { projects: ["/a", "/b"] };
  expect(withDefaultBotProject(draft, "/a")).toBe(draft);
  expect(withDefaultBotProject(draft, "/missing")).toBe(draft);
  expect(withoutBotProject(draft, "/missing")).toBe(draft);
  expect(botProjects({ projects: [] })).toEqual([]);
});

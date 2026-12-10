import { expect, test } from "nsh/test";
import { installedSkills, projectAgentCommands, slashSuggestions, withSlashCommand } from "../../src/features/chat/slash-commands";

test("Agent command projection keeps only documented keys and preserves order and optional hint", () => {
  const commands = projectAgentCommands({ kind: "agent", agentCommands: [
    { name: "review", description: "Inspect changes", hint: "Check tests", privateValue: "secret" },
    { name: "refactor", description: "Improve structure" },
  ] });
  expect(commands).toEqual([
    { name: "review", description: "Inspect changes", hint: "Check tests" },
    { name: "refactor", description: "Improve structure" },
  ]);
});

test("legacy missing commands and group bots never borrow Agent commands", () => {
  expect(projectAgentCommands({ id: "legacy" })).toEqual([]);
  expect(projectAgentCommands({ id: "group", kind: "group", agentCommands: [{ name: "review", description: "No group command" }] })).toEqual([]);
});

test("an invalid command row rejects the complete list rather than consuming a valid prefix", () => {
  expect(projectAgentCommands({ agentCommands: [{ name: "valid", description: "Valid" }, { name: "invalid", description: 5 }] })).toEqual([]);
  expect(projectAgentCommands({ agentCommands: null })).toEqual([]);
  expect(projectAgentCommands({ agentCommands: [{ name: "invalid", description: "No", hint: false }] })).toEqual([]);
});

test("slash filtering is case-insensitive and insertion only completes a leading slash query", () => {
  const config = { id: "bot", kind: "agent", agentCommands: [{ name: "Review", description: "Review changes" }, { name: "refactor", description: "Refactor" }] };
  expect(slashSuggestions(config, "/rev").map(command => command.name)).toEqual(["Review"]);
  expect(slashSuggestions(config, "please /rev")).toEqual([]);
  expect(withSlashCommand("/rev", { name: "Review", description: "Review changes" })).toBe("/Review ");
  expect(withSlashCommand("reply", { name: "Review", description: "Review changes" })).toBe(null);
});

test("only explicitly enabled installed skills become slash commands and insert their exact ID", () => {
  const skills = installedSkills({ items: [
    { id: "pdf", name: "PDF guide", description: "Read PDF files", source: "hidden" },
    { id: "unused", name: "Unused guide", description: "Not enabled" },
  ] });
  const config = { id: "bot", kind: "agent", skills: ["pdf"] };
  const commands = slashSuggestions(config, "/pdf", skills);
  expect(commands).toEqual([{ name: "pdf", description: "Read PDF files", skillId: "pdf" }]);
  expect(slashSuggestions(config, "/PDF", skills).map(command => command.name)).toEqual(["pdf"]);
  expect(withSlashCommand("/pdf", commands[0]!)).toBe("/pdf ");
  expect(installedSkills({ items: [{ id: "ok", name: "ok", description: "ok" }, { id: 3, name: "bad", description: "bad" }] })).toEqual([]);
});

test("group slash candidates aggregate only skills enabled by every resolved explicit member", () => {
  const group = { id: "group", kind: "group", members: ["a", "b"], agentCommands: [{ name: "raw", description: "not a group command" }] };
  const skills = [{ id: "pdf", name: "PDF guide", description: "Read PDF files" }, { id: "unused", name: "Unused", description: "Disabled" }];
  const members = [{ id: "a", skills: [] }, { id: "b", skills: ["pdf", "not-installed"] }];
  expect(slashSuggestions(group, "/pdf", skills, members)).toEqual([{ name: "pdf", description: "Read PDF files", skillId: "pdf" }]);
  expect(slashSuggestions(group, "/raw", skills, members)).toEqual([]);
  expect(slashSuggestions(group, "/pdf", skills, [{ id: "a", skills: [] }])).toEqual([]);
  expect(slashSuggestions({ ...group, members: ["a", "a"] }, "/pdf", skills, members)).toEqual([]);
  expect(slashSuggestions(group, "/pdf", skills, [{ id: "a", skills: [] }, { id: "b" }])).toEqual([]);
});

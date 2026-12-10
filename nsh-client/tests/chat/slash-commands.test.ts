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

test("legacy missing commands and group bots produce an empty list", () => {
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

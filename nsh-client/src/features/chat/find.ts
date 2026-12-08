import { TextView, type TextViewBlock, type TextViewInline } from "nsh/base";
import { string } from "../contracts";
import type { ChatEntry } from "./contracts";
import { entryKey, entryTarget } from "./session";

export type FindRange = { start: number; end: number };
export type FindMatch = FindRange & { entry: string; block: number; text: string };
export const MAX_FIND_MATCHES = 2000;
const MAX_FIND_UNITS = 2 * 1024 * 1024;

function fold(text: string): string {
  let folded = "";
  for (const character of text) folded += character.toLocaleLowerCase().replace(/ς/g, "σ");
  return folded;
}

export function findRanges(text: string, query: string, limit = MAX_FIND_MATCHES): FindRange[] {
  const needle = fold(query);
  if (!needle.trim() || limit <= 0) return [];
  const haystack = fold(text);
  const starts = new Uint32Array(haystack.length);
  const ends = new Uint32Array(haystack.length);
  let foldedOffset = 0;
  let offset = 0;
  for (const character of text) {
    const lowered = fold(character);
    for (let index = 0; index < lowered.length; index++) {
      starts[foldedOffset] = offset;
      ends[foldedOffset++] = offset + character.length;
    }
    offset += character.length;
  }
  const matches: FindRange[] = [];
  for (let position = haystack.indexOf(needle); position !== -1 && matches.length < limit; position = haystack.indexOf(needle, position + needle.length)) {
    matches.push({ start: starts[position], end: ends[position + needle.length - 1] });
  }
  return matches;
}

function inlineText(content: readonly TextViewInline[], depth = 0): string {
  if (depth > 64) return "";
  return content.map(node => {
    if (node.type === "text" || node.type === "keyboard") return node.text;
    if (node.type === "code") return node.code;
    if (node.type === "break") return "\n";
    if ("content" in node && node.content) return inlineText(node.content, depth + 1);
    if (node.type === "custom") return node.text ?? "";
    return "";
  }).join("");
}

function blockText(blocks: readonly TextViewBlock[], depth = 0): string[] {
  if (depth > 64) return [];
  return blocks.flatMap(node => {
    if (node.type === "paragraph" || node.type === "heading") return [inlineText(node.content)];
    if (node.type === "codeBlock") return [node.code];
    if (node.type === "blockquote") return blockText(node.children, depth + 1);
    if (node.type === "list") return node.items.flatMap(item => blockText(item.children, depth + 1));
    if (node.type === "table") return [...node.head.map(cell => inlineText(cell.content)), ...(node.rows ?? []).flatMap(row => row.map(cell => inlineText(cell.content)))];
    if (node.type === "details") return [inlineText(node.summary), ...node.open ? blockText(node.children, depth + 1) : []];
    if (node.type === "custom") return [...node.text ? [node.text] : [], ...node.content ? [inlineText(node.content)] : [], ...node.children ? blockText(node.children, depth + 1) : []];
    return [];
  });
}

export function searchableBlocks(entry: ChatEntry): string[] {
  if (entry.data.removed === true || entry.kind === "permission" || entry.kind === "notice" && entry.data.decision === true) return [];
  if (entry.kind === "user") return [entry.text];
  const source = entry.text || string(entry.data.output);
  if (!source || source.length > MAX_FIND_UNITS) return [];
  const document = TextView.parse(source);
  return [...blockText(document.blocks), ...(document.footnotes ?? []).flatMap(note => blockText(note.children))];
}

function sameMatch(left: FindMatch, right: FindMatch): boolean {
  return left.entry === right.entry && left.block === right.block && left.start === right.start && left.end === right.end;
}

export class ConversationFind {
  matches: FindMatch[] = [];
  active = 0;
  truncated = false;
  private query = "";

  update(entries: readonly ChatEntry[], query: string): void {
    const previous = this.query === query ? this.current() : null;
    this.query = query;
    this.matches = [];
    this.active = 0;
    this.truncated = false;
    if (!query.trim()) return;
    let remaining = MAX_FIND_UNITS;
    search: for (const entry of entries) {
      const source = entry.text || string(entry.data.output);
      if (source.length > remaining) { this.truncated = true; continue; }
      remaining -= source.length;
      const blocks = searchableBlocks(entry);
      for (let block = 0; block < blocks.length; block++) {
        const text = blocks[block];
        const ranges = findRanges(text, query, MAX_FIND_MATCHES + 1 - this.matches.length);
        for (const range of ranges) this.matches.push({ ...range, entry: entryKey(entryTarget(entry)), block, text });
        if (this.matches.length > MAX_FIND_MATCHES) {
          this.matches.length = MAX_FIND_MATCHES;
          this.truncated = true;
          break search;
        }
      }
    }
    if (previous) {
      const retained = this.matches.findIndex(match => sameMatch(match, previous));
      this.active = Math.max(0, retained);
    }
  }

  step(forward: boolean): FindMatch | null {
    if (this.matches.length) this.active = (this.active + (forward ? 1 : -1) + this.matches.length) % this.matches.length;
    return this.current();
  }

  current(): FindMatch | null { return this.matches[this.active] ?? null; }
}

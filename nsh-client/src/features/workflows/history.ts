import type { JsonObject } from "../contracts";

export class GraphHistory {
  private past: string[] = [];
  private future: string[] = [];
  private readonly budget = 2 * 1024 * 1024;

  canUndo(): boolean { return this.past.length > 0; }
  canRedo(): boolean { return this.future.length > 0; }

  record(current: JsonObject, next: JsonObject): void {
    const before = JSON.stringify(current);
    if (before === JSON.stringify(next)) return;
    this.future = [];
    this.past.push(before);
    this.trim(this.past);
  }

  undo(current: JsonObject): JsonObject | null { return this.move(this.past, this.future, current); }
  redo(current: JsonObject): JsonObject | null { return this.move(this.future, this.past, current); }
  clear(): void { this.past = []; this.future = []; }

  private trim(stack: string[]): void {
    let bytes = stack.reduce((total, entry) => total + new TextEncoder().encode(entry).length, 0);
    while (stack.length > 16 || bytes > this.budget) bytes -= new TextEncoder().encode(stack.shift()!).length;
  }

  private move(source: string[], destination: string[], current: JsonObject): JsonObject | null {
    const value = source.pop();
    if (value === undefined) return null;
    destination.push(JSON.stringify(current));
    this.trim(destination);
    return JSON.parse(value) as JsonObject;
  }
}

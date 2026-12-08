import { signal } from "nsh";
import type { JsonObject } from "../features/contracts";

export interface ThreadOpenTarget {
  botId: string;
  taskId: string;
  threadId: string;
}

interface ThreadOpenState {
  target: ThreadOpenTarget;
  pending: boolean;
  error: string;
}

export function createThreadNavigation(command: (name: string, payload: JsonObject) => Promise<unknown>) {
  const state = signal<ThreadOpenState | null>(null);
  let revision = 0;
  const open = async (target: ThreadOpenTarget): Promise<boolean> => {
    if (!target.botId || !target.taskId || !target.threadId || state()?.pending) return false;
    const request = ++revision;
    const captured = { ...target };
    state.set({ target: captured, pending: true, error: "" });
    try {
      await command("loadThread", { ...captured });
      if (request === revision) state.set(null);
      return true;
    } catch (error) {
      if (request === revision) state.set({ target: captured, pending: false, error: String(error) });
      return false;
    }
  };
  const retry = (): Promise<boolean> => {
    const current = state();
    return current && !current.pending ? open(current.target) : Promise.resolve(false);
  };
  return { state: () => state(), open, retry };
}

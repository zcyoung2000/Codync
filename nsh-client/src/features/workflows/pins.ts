import { Storage, signal } from "nsh";

export const WORKFLOW_PIN_KEY = "codync.workflow.pins.v1";
const LIMIT = 20;

export function normalizeWorkflowPins(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return [...new Set(value.filter((id): id is string => typeof id === "string" && id.length > 0 && id.length <= 200))].slice(-LIMIT);
}

export function updateWorkflowPins(current: readonly string[], id: string, pinned: boolean): string[] {
  if (!id || id.length > 200) return [...current];
  const without = current.filter(value => value !== id);
  return pinned ? [...without, id].slice(-LIMIT) : without;
}

export function createWorkflowPinStore(storage: Pick<typeof Storage, "getItem" | "setItem"> = Storage) {
  const ids = signal<string[]>([]);
  const ready = signal(false);
  const error = signal("");
  const pending = signal(0);
  let writes = Promise.resolve();
  const loading = storage.getItem(WORKFLOW_PIN_KEY).then(saved => {
    if (saved) {
      const parsed: unknown = JSON.parse(saved);
      if (!Array.isArray(parsed)) throw new Error("Invalid workflow pins");
      ids.set(normalizeWorkflowPins(parsed));
    }
    ready.set(true);
  }).catch(() => { error.set("本机置顶读取失败，未覆盖已存内容；置顶暂不可用。"); });
  return {
    ids: () => ids(), ready: () => ready(), error: () => error(), busy: () => pending() > 0,
    update(id: string, pinned: boolean): Promise<void> {
      if (!ready()) return Promise.reject(new Error("本机图钉仍在读取；未修改。"));
      pending.update(count => count + 1);
      const write = writes.then(async () => {
        const next = updateWorkflowPins(ids(), id, pinned);
        if (next.length === ids().length && next.every((value, index) => value === ids()[index])) return;
        await storage.setItem(WORKFLOW_PIN_KEY, JSON.stringify(next));
        ids.set(next);
        error.set("");
      });
      writes = write.catch(() => { error.set("本机置顶尚未保存，保留上次已存结果；没有自动重试。"); }).finally(() => pending.update(count => count - 1));
      return write;
    },
    async settle(): Promise<void> { await loading; await writes; },
  };
}

export type WorkflowPinStore = ReturnType<typeof createWorkflowPinStore>;
let localPins: WorkflowPinStore | undefined;
export function localWorkflowPins(): WorkflowPinStore { return localPins ??= createWorkflowPinStore(); }

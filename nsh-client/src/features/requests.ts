import { cleanup, effect, signal, untracked } from "nsh";
import type { FeatureClient, Json, JsonObject } from "./contracts";

export function createRead(client: FeatureClient, method: string, body: () => JsonObject | null) {
  const value = signal<Json>(null);
  const error = signal("");
  const loading = signal(false);
  let generation = 0;
  let disposed = false;
  const refresh = async () => {
    const requested = body();
    const ticket = ++generation;
    if (!requested || !client.online()) { value.set(null); loading.set(false); return; }
    loading.set(true);
    error.set("");
    try {
      const answer = await client.read(method, requested);
      if (!disposed && ticket === generation) value.set(answer);
    } catch (failure) {
      if (!disposed && ticket === generation) error.set(failure instanceof Error ? failure.message : String(failure));
    } finally {
      if (!disposed && ticket === generation) loading.set(false);
    }
  };
  effect(() => { body(); client.online(); untracked(() => { value.set(null); void refresh(); }); });
  cleanup(() => { disposed = true; generation++; });
  return { value: () => value(), error: () => error(), loading: () => loading(), refresh };
}

export function createMutation(client: FeatureClient, refresh?: () => Promise<void>) {
  const pending = signal(false);
  const uncertain = signal(false);
  const error = signal("");
  const run = async (method: string, body: JsonObject, label: string) => {
    if (pending() || uncertain() || !client.online()) return null;
    pending.set(true);
    error.set("");
    try {
      const result = await client.mutate(method, body, label);
      if (result.outcome === "unknown") uncertain.set(true);
      if (result.outcome !== "succeeded") error.set(result.message);
      client.notify(result.message);
      if (result.outcome === "succeeded") await refresh?.();
      return result;
    } catch (failure) {
      uncertain.set(true);
      error.set(`结果未确认，未自动重试：${failure instanceof Error ? failure.message : String(failure)}`);
      return null;
    } finally { pending.set(false); }
  };
  return { run, pending: () => pending(), uncertain: () => uncertain(), error: () => error(), blocked: () => pending() || uncertain() || !client.online() };
}

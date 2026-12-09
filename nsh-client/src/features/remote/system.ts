import { UrlScheme } from "nsh";
import type { RemoteSessionClient } from "./session-contract";
import { RemoteController } from "./controller";

export function attachRemoteCallbacks(client: RemoteSessionClient): () => void {
  let active = true;
  let queued = 0;
  let tail = Promise.resolve();
  const controller = new RemoteController(client);
  const stop = UrlScheme.on("open", ({ url }) => {
    if (!active || queued >= 16) return;
    queued += 1;
    tail = tail.then(async () => {
      if (!active) return;
      await controller.refresh();
      if (active) await controller.receiveCallback(url);
    }).catch(() => {}).finally(() => { queued -= 1; });
  });
  return () => { active = false; stop(); controller.dispose(); };
}

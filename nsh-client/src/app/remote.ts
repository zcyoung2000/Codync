import { RemoteSession } from "codync-native";
import accountConfig from "../../account-config.json";
import { createRemoteAppRuntime as createRuntime } from "./remote-runtime";
import type { RemoteAppRuntime } from "./remote-runtime";

export type { RemoteAppRuntime } from "./remote-runtime";

let applicationRuntime: RemoteAppRuntime | null = null;

export function createRemoteAppRuntime(): RemoteAppRuntime {
  if (!applicationRuntime) applicationRuntime = createRuntime(new RemoteSession(), accountConfig);
  return applicationRuntime;
}

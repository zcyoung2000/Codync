import type { RemoteClient } from "../features/remote/contract";

export const unavailableRemote: RemoteClient = {
  scope: () => null,
  revision: () => 0,
  async readRemote() { throw new Error("当前客户端尚未接通远程会话。"); },
  async mutateRemote(_action, body) { return { id: "", scope: body.expectedScope, outcome: "notSent", message: "远程连接暂不可用，本次未提交。" }; },
};

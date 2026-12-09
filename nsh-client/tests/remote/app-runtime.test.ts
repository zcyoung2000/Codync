import { expect, test } from "nsh/test";
import type { RemoteAppPort } from "../../src/app/remote-runtime";
import { createRemoteAppRuntime } from "../../src/app/remote-runtime";

const scope = "11111111-1111-4111-8111-111111111111";
const config = { environment: "main", clerkPublishableKey: "pk_test_fixture", cloudURL: "https://api.codync.dev" };

class RuntimePort implements RemoteAppPort {
  events: string[] = [];
  active = false;
  closed = false;
  polls = 0;
  starts = 0;
  configurationValid = true;

  configureRemote(body: unknown): unknown {
    this.events.push("configure");
    expect(Object.keys(body as object).sort()).toEqual(["bundleId", "callbackScheme", "clerkPublishableKey", "cloudURL", "environment"]);
    return this.configurationValid ? { ok: true, configured: true, active: false, configuration: { environment: "main", cloudURL: "https://api.codync.dev", callbackScheme: "dev.codync.desktop.nsh", bundleId: "dev.codync.desktop.nsh", callbackURI: "dev.codync.desktop.nsh://callback" } } : { ok: false };
  }

  startRemote(): unknown {
    this.events.push("start");
    this.starts += 1;
    this.active = true;
    return { ok: true, configured: true, active: true };
  }

  poll(): unknown {
    this.polls += 1;
    return { scope: this.active ? scope : null, revision: 0, locked: false, starting: false, error: null, receipts: [], configured: true, active: this.active, closed: this.closed };
  }

  async readRemote(): Promise<unknown> { throw new Error("unused fixture read"); }
  async mutateRemote(): Promise<unknown> { throw new Error("unused fixture mutation"); }
  async acknowledge(): Promise<unknown> { throw new Error("unused fixture acknowledgement"); }
  close(): void { this.events.push("native-close"); this.closed = true; }
  dispose(): void { this.events.push("dispose"); }
}

test("Remote startup configures one inert native session and never starts from construction", async () => {
  const port = new RuntimePort();
  const runtime = createRemoteAppRuntime(port, config, { attachCallbacks: () => { port.events.push("attach"); return () => { port.events.push("detach"); }; }, pollMs: 0 });
  expect(createRemoteAppRuntime(port, config)).toBe(runtime);
  expect(port.events).toEqual(["configure"]);
  expect(port.starts).toBe(0);
  expect(runtime.status()).toBe("disabled");
  expect(await runtime.activate()).toBe(false);
  expect(port.starts).toBe(0);
  runtime.close();
});

test("Remote activation is explicit once, attaches one callback listener, and teardown fences polling", async () => {
  const port = new RuntimePort();
  const runtime = createRemoteAppRuntime(port, config, { activationEnabled: true, attachCallbacks: () => { port.events.push("attach"); return () => { port.events.push("detach"); }; }, pollMs: 0 });
  expect(await runtime.activate()).toBe(true);
  expect(await runtime.activate()).toBe(true);
  expect(port.starts).toBe(1);
  expect(port.events).toEqual(["configure", "start", "attach"]);
  expect(runtime.status()).toBe("active");
  const polls = port.polls;
  runtime.close();
  runtime.close();
  runtime.client.sync();
  expect(port.events).toEqual(["configure", "start", "attach", "detach", "native-close", "dispose"]);
  expect(port.polls).toBe(polls);
  expect(runtime.status()).toBe("closed");
});

test("invalid public configuration fails closed without starting or installing a callback listener", async () => {
  const port = new RuntimePort();
  port.configurationValid = false;
  const runtime = createRemoteAppRuntime(port, config, { attachCallbacks: () => { port.events.push("attach"); return () => {}; }, pollMs: 0 });
  expect(runtime.status()).toBe("failed");
  expect(await runtime.activate()).toBe(false);
  expect(port.starts).toBe(0);
  expect(port.events).toEqual(["configure"]);
  runtime.close();
});

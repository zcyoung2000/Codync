import { Bridge, Session } from "codync-native";
import { Buffer } from "buffer";
import data from "./data.json";

type ObjectValue = Record<string, any>;
export type Operation = "saveArtifact" | "saveBotFile" | "openArtifactInBrowser";
const object = (value: unknown): ObjectValue => {
  if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("Object required");
  return value as ObjectValue;
};
const pause = () => new Promise<void>(resolve => setTimeout(resolve, 25));
const equal = (actual: unknown, expected: unknown): boolean => {
  if (actual === expected) return true;
  if (!actual || !expected || typeof actual !== "object" || typeof expected !== "object") return false;
  const left = Object.keys(actual); const right = Object.keys(expected);
  return left.length === right.length && left.every(key => right.includes(key) && equal((actual as ObjectValue)[key], (expected as ObjectValue)[key]));
};

export function harness(report: (value: string) => void) {
  const session = new Session();
  let closed = false;
  let retiring = false;
  let artifact: ObjectValue | null = null;
  let files: ObjectValue[] = [];
  let active: { method: Operation; requestId: string; generation: string; sessionId: string; fileId?: string } | null = null;
  const poll = () => object(session.poll());
  const current = () => {
    const state = poll();
    if (closed || state.closed || state.busy || state.selecting || state.snapshot?.online !== true
      || state.snapshot?.selectedBot !== data.botId || state.snapshot?.selectedThread != null) throw new Error("Fixture main-chat context is not ready");
    return state;
  };
  const wait = async (condition: () => boolean) => {
    const deadline = Date.now() + 15_000;
    while (!condition()) {
      if (closed || Date.now() > deadline) throw new Error("Fixture context wait expired");
      await pause();
    }
  };
  const waitSelected = async (botId: string) => wait(() => {
    const state = poll();
    return state.busy !== true && state.selecting === false && state.snapshot?.online === true
      && state.snapshot?.selectedBot === botId && state.snapshot?.selectedThread == null;
  });
  const command = async (name: string, body: ObjectValue) => {
    const admission = object(session.command(name, body));
    if (admission.ok !== true || typeof admission.requestId !== "string") throw new Error("Command admission failed");
    await wait(() => poll().commands?.[admission.requestId]?.pending === false);
    const result = poll().commands[admission.requestId];
    session.command("ackCommand", { id: admission.requestId });
    if (result.ok !== true) throw new Error("Command failed: " + JSON.stringify(result.error));
  };
  const read = async (method: string, extra: ObjectValue) => {
    const before = current();
    const body = { botId: data.botId, generation: before.generation, ...extra };
    const reply = object(await session.read(method, body));
    const after = current();
    if (reply.ok !== true || reply.sessionId !== before.sessionId || reply.generation !== before.generation
      || reply.method !== method || reply.botId !== data.botId || !equal(reply.request, body)
      || after.sessionId !== before.sessionId || after.generation !== before.generation
      || reply.context?.historyGeneration !== after.snapshot.historyGeneration) throw new Error("Read failed or changed context: " + method);
    return object(reply.value);
  };
  const cancel = () => {
    if (!active) { report("cancel: no active request"); return false; }
    const { method, requestId, generation } = active;
    const accepted = method === "saveArtifact" ? session.cancelArtifactSave(requestId, generation)
      : method === "saveBotFile" ? session.cancelBotFileSave(requestId, generation)
      : session.cancelArtifactOpen(requestId, generation);
    report("cancel accepted=" + accepted + "; terminal receipt still pending");
    return accepted;
  };
  const close = () => {
    if (closed) return;
    cancel(); closed = true; session.close();
    report("Session closed; outstanding receipt may be lost. No automatic retry.");
  };
  return {
    poll,
    async connect() {
      await command("connect", {});
      await wait(() => poll().snapshot?.online === true && poll().snapshot?.bots?.some((bot: ObjectValue) => bot.id === data.botId));
      await command("select", { botId: data.botId });
      await waitSelected(data.botId);
      const catalog = await read("library", {});
      if (!Array.isArray(catalog.items) || catalog.items.length !== 3) throw new Error("Unexpected fixture catalog");
      artifact = catalog.items.find((row: ObjectValue) => row.kind === "artifact")?.artifact ?? null;
      files = catalog.items.filter((row: ObjectValue) => row.kind === "file");
      if (!artifact || artifact.id !== data.artifactId || artifact.botId !== data.botId || artifact.sha256 !== Bridge.digest(data.html)
        || artifact.size !== Buffer.from(data.html).length || files.length !== 2) throw new Error("Not the fixed fixture artifact");
      for (const [identity, entry, content, name] of [[data.fileId, data.entryId, data.fileLine.repeat(data.fileRepeats), data.fileName],
        [data.emptyId, data.emptyEntryId, "", data.emptyName]]) {
        const row = files.find(row => row.file.id === identity);
        if (!row || row.entryId !== entry || row.file.size !== Buffer.from(content).length
          || row.file.sha256 !== Bridge.digest(content) || row.file.name !== name) throw new Error("Not the fixed fixture FileRow");
      }
      report("READY " + data.marker);
    },
    async verifyReads() {
      if (!artifact) throw new Error("Connect first");
      const answer = await read("readArtifact", { artifact });
      const html = Buffer.from(answer.data, "base64").toString("utf8");
      if (answer.integrity !== "sha256" || html !== data.html || Bridge.digest(html) !== artifact.sha256) throw new Error("Artifact hash mismatch");
      for (const row of files) {
        let offset = 0; let text = "";
        do {
          const reply = await read("readFile", { entryId: row.entryId, fileId: row.file.id, offset });
          const expected = { entryId: row.entryId, fileId: row.file.id, name: row.file.name,
            size: row.file.size, sha256: row.file.sha256, offset };
          const bytes = Buffer.from(reply.data, "base64");
          if (!equal(reply.target, expected) || reply.integrity !== "chunk-only-verify-whole-file-sha256"
            || bytes.length !== Math.min(384 * 1024, row.file.size - offset) || bytes.toString("base64") !== reply.data) throw new Error("Chunk target/size mismatch");
          text += bytes.toString("utf8"); offset += bytes.length;
        } while (offset < row.file.size);
        if (Bridge.digest(text) !== row.file.sha256) throw new Error("File whole SHA mismatch");
      }
      report("READS VERIFIED artifact + multichunk file + empty file");
    },
    async run(method: Operation, empty = false) {
      if (active || retiring || !artifact) throw new Error("Connect first; one operation at a time");
      const state = current();
      const requestId = crypto.randomUUID();
      const row = files.find(row => row.file.id === (empty ? data.emptyId : data.fileId))!;
      const request = { requestId, botId: data.botId, generation: state.generation,
        ...(method === "saveBotFile" ? { entryId: row.entryId, file: row.file } : { artifact }) };
      const ticket = { method, requestId, generation: state.generation, sessionId: state.sessionId,
        ...(method === "saveBotFile" ? { fileId: row.file.id } : {}) };
      active = ticket;
      report("PENDING " + method + " " + requestId);
      try {
        const result = object(await session[method](request));
        if (result.method !== method || result.requestId !== requestId || result.sessionId !== state.sessionId
          || result.generation !== state.generation || result.botId !== data.botId
          || (method === "saveBotFile" ? result.fileId !== row.file.id || result.entryId !== row.entryId : result.artifactId !== artifact.id)) throw new Error("Terminal receipt identity mismatch");
        if (result.outcome === "saved" && method === "saveBotFile" && !equal(result.target,
          { botId: data.botId, entryId: row.entryId, fileId: row.file.id, name: row.file.name, size: row.file.size, sha256: row.file.sha256 })) throw new Error("Saved file target mismatch");
        report("RECEIPT " + JSON.stringify(result));
        return result;
      } catch (error) {
        report("UNCONFIRMED " + String(error) + "; inspect destination, never automatically retry");
        throw error;
      } finally {
        if (active === ticket) active = null;
      }
    },
    cancel,
    async switchBot() {
      retiring = true; cancel();
      await command("select", { botId: data.otherBotId });
      await waitSelected(data.otherBotId);
      report("Selected other fixture Bot; original operation retired");
    },
    close,
    dispose() { close(); session.dispose(); },
  };
}

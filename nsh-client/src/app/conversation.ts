import { Buffer } from "buffer";
import { createHash } from "crypto";
import { cleanup, effect, signal, untracked } from "nsh";
import { array, number, object, string, type JsonObject, type MutationResult } from "../features/contracts";
import type { ActionReceipt, Attachment, ChatEntry, ChatTarget, Conversation, EntryTarget, FilePreview, ReactionObservation, ReactionResult, SendReceipt } from "../features/chat/contracts";
import { actionAllowed, currentEntry, entryTarget, laneKey, replyable, sameTarget } from "../features/chat/session";
import { entryFiles, fileCurrent, threadContext, threadPrompt } from "../features/chat/model";
import { dimensions } from "../features/library/io";
import { openLibraryArtifact } from "../features/library/ports";
import type { AppStore, CommandTicket } from "./store";
import { sameValue } from "./protocol";
import { discardChatUpload, stageChatUpload } from "./uploads";
import { ThreadHistoryPages } from "./thread-history";
import { MainHistoryPages } from "./main-history";
import { mainHistorySource, readMainHistoryPage } from "./main-history-adapter";

type SubmittedSend = { target: ChatTarget; sessionId: string; runtimeId: string; commandId?: string; nonce?: string; source: "chat" | "library"; captured: boolean };
type PendingSendCommand = { target: ChatTarget; ticket: CommandTicket; source: "chat" | "library" };
type SubmittedStop = { target: ChatTarget; sessionId: string; runtimeId: string };
const CHUNK = 384 * 1024;
const actionOutcomes: Record<string, MutationResult["outcome"]> = { Succeeded: "succeeded", Rejected: "failed", NotSent: "notSent", Unknown: "unknown" };
const sendOutcomes: Record<string, SendReceipt["outcome"]> = { Sent: "sent", NotSent: "notSent", Rejected: "rejected", Unknown: "unknown" };
const reactionSources: Record<string, ReactionObservation["source"]> = { CanonicalResponse: "canonical", ExplicitFreshRead: "freshRead", LiveEvent: "event" };
const sendCommandKey = (id: string) => `command:${id}`;

class NativeRefusal extends Error {}

export function createConversation(store: AppStore): Conversation {
  const sends = new Map<string, SubmittedSend>();
  const sendCommandAliases = new Map<string, string>();
  const pendingSendCommands = new Map<string, PendingSendCommand>();
  const stops = new Map<string, SubmittedStop>();
  const threadHistoryRevision = signal(0);
  const threadHistory = new ThreadHistoryPages(() => threadHistoryRevision.update(value => value + 1));
  const mainHistoryRevision = signal(0);
  const mainHistory = new MainHistoryPages(() => mainHistoryRevision.update(value => value + 1));
  const acknowledged = new Set<string>();
  const lanes = new Map<string, string>();
  const acknowledgements = new Map<string, { command: string; id: string; source?: "chat" | "library"; recorded: () => boolean }>();
  const flush = (source?: "chat" | "library") => {
    for (const [key, receipt] of acknowledgements) {
      if (receipt.source !== source || !receipt.recorded()) continue;
      acknowledgements.delete(key);
      void store.command(receipt.command, { id: receipt.id }).then(() => {
        if (receipt.command === "ackApi") stops.delete(receipt.id);
        if (receipt.command !== "ackSend") return;
        const submission = sends.get(receipt.id);
        sends.delete(receipt.id);
        if (submission?.commandId) sendCommandAliases.delete(sendCommandKey(submission.commandId));
        acknowledged.add(receipt.id);
        if (acknowledged.size > 512) acknowledged.delete(acknowledged.values().next().value!);
      }).catch(error => store.notify(`原回执仍保留：${String(error)}`));
    }
  };
  cleanup(store.chatSession.subscribe(() => flush()));
  let localSequence = 0;
  const localId = () => `not-submitted:${++localSequence}`;
  const target = (): ChatTarget | null => {
    const botId = store.botId();
    const epoch = Number(store.generation());
    if (!botId || !Number.isSafeInteger(epoch)) return null;
    const thread = object(store.snapshot().selectedThread);
    return { botId, epoch, ...(thread.botId === botId && string(thread.taskId) && string(thread.threadId) ? { taskId: string(thread.taskId), threadId: string(thread.threadId) } : {}) };
  };
  const liveMessages = (main = false): ChatEntry[] => {
    const selected = target();
    if (!selected) return [];
    const owner = main ? selected.botId : selected.threadId ?? selected.botId;
    return array(store.snapshot()[!main && selected.threadId ? "threadMessages" : "messages"]).map(object).filter(row => row.botId === owner && row.truncated !== true).map(row => {
      const data = object(row.data);
      const revision = row.rev;
      return { id: string(row.id), botId: owner, seq: number(row.seq, -1), kind: string(row.kind), text: string(row.text),
        data: { ...data, ...(data.status === undefined && row.status !== undefined ? { status: row.status } : {}) },
        ...(typeof revision === "number" && Number.isSafeInteger(revision) && revision >= 0 ? { rev: revision } : {}), local: string(row.id).startsWith("local-") };
    });
  };
  const observeMainHistory = () => untracked(() => mainHistory.observe(mainHistorySource(store.state(), liveMessages(true))));
  cleanup(store.subscribePoll(observeMainHistory));
  observeMainHistory();
  const messages = (): ChatEntry[] => {
    threadHistoryRevision();
    mainHistoryRevision();
    const selected = target();
    const live = liveMessages();
    if (!selected) return [];
    if (!selected.threadId) return mainHistory.messages(mainHistorySource(store.state(), live));
    return threadHistory.messages(selected, string(store.snapshot().historyGeneration), live);
  };
  const check = (wanted: ChatTarget) => {
    store.tick();
    if (!store.online() || !sameTarget(target(), wanted)) throw new Error("聊天目标已变化或 Host 离线，本次未提交。");
  };
  const scoped = (wanted: ChatTarget) => ({ botId: wanted.botId, generation: String(wanted.epoch) });
  const admitted = async (ticket: CommandTicket, requireRuntimeId = false): Promise<JsonObject> => {
    const result = await store.complete(ticket);
    if (result.command !== ticket.name || result.generation !== ticket.generation || !sameValue(result.context, ticket.context)) throw new Error("命令回执不匹配，原请求保留。");
    if (result.ok === false) { store.acknowledge("ackCommand", ticket.id); throw new NativeRefusal(string(object(result.error).message, "原生层拒绝了请求。")); }
    if (result.ok !== true) throw new Error("命令结果未确认，原请求保留。");
    if (requireRuntimeId && !string(result.runtimeId)) throw new Error("原生层尚未提供原发送编号；命令回执仍保留。");
    store.acknowledge("ackCommand", ticket.id);
    return result;
  };
  const outcome = (value: unknown): MutationResult["outcome"] => actionOutcomes[string(value)] ?? "unknown";
  const terminalSend = (submission: SubmittedSend, row: JsonObject): SendReceipt => {
    const valid = row.id === submission.runtimeId && row.botId === (submission.target.threadId ?? submission.target.botId)
      && !!string(row.nonce) && (!submission.nonce || submission.nonce === row.nonce);
    const classified = valid ? sendOutcomes[string(row.outcome)] ?? "unknown" : "unknown";
    if (valid) submission.nonce = string(row.nonce);
    if (classified !== "unknown") {
      lanes.delete(laneKey(submission.target));
      acknowledgements.set(`send:${submission.runtimeId}`, { command: "ackSend", id: submission.runtimeId, source: submission.source, recorded: () => {
        const state = store.chatSession.sendState(submission.target);
        return !state.pending && !state.unknown && !state.failed;
      } });
    }
    return { id: submission.runtimeId, ...(submission.commandId ? { commandId: submission.commandId } : {}), target: { ...submission.target }, outcome: classified, message: classified === "sent" ? "Host 已确认原消息送达。" : classified === "unknown" ? "原请求结果未确认，保留草稿且不会重发。" : "Host 未接受原消息，草稿保留。", ...(submission.nonce ? { nonce: submission.nonce } : {}) };
  };
  const waitSend = async (submission: SubmittedSend): Promise<SendReceipt> => {
    try {
      const row = await store.wait(state => {
        if (state.sessionId !== submission.sessionId) return null;
        const match = array(object(state.snapshot).sendReceipts).map(object).find(receipt => receipt.id === submission.runtimeId);
        return match && match.outcome !== "Sending" ? match : null;
      }, 60_000);
      return terminalSend(submission, row);
    } catch (error) { return { id: submission.runtimeId, ...(submission.commandId ? { commandId: submission.commandId } : {}), target: { ...submission.target }, outcome: "unknown", message: String(error), ...(submission.nonce ? { nonce: submission.nonce } : {}) }; }
  };
  const notSent = (wanted: ChatTarget, message: string): SendReceipt => ({ id: localId(), target: { ...wanted }, outcome: "notSent", message });
  const waitStop = async (submission: SubmittedStop): Promise<ActionReceipt> => {
    try {
      const receipt = await store.wait(state => state.sessionId === submission.sessionId
        ? array(object(state.snapshot).apiReceipts).map(object).find(row => row.id === submission.runtimeId) ?? null : null);
      if (receipt.botId !== (submission.target.threadId ?? submission.target.botId) || receipt.label !== "stop") throw new Error("停止回执目标或命令不匹配。");
      const classified = outcome(receipt.outcome);
      if (classified !== "unknown") acknowledgements.set(`stop:${submission.runtimeId}`, { command: "ackApi", id: submission.runtimeId, recorded: () => {
        const state = store.chatSession.stopState(submission.target);
        return !!state && !state.pending && !state.unknown && state.receipt?.id === submission.runtimeId && sameTarget(state.receipt.target, submission.target);
      } });
      return { id: submission.runtimeId, target: { ...submission.target }, outcome: classified, message: string(receipt.message) };
    } catch (error) { return { id: submission.runtimeId, target: { ...submission.target }, outcome: "unknown", message: String(error) }; }
  };
  const reaction = async (wanted: ChatTarget, entry: EntryTarget, emoji?: string): Promise<ReactionResult> => {
    try { check(wanted); } catch (error) { return { id: localId(), target: entry, outcome: "notSent", message: String(error) }; }
    if (!currentEntry(port, wanted, entry)) return { id: localId(), target: entry, outcome: "notSent", message: "消息已变化，本次未提交。" };
    let ticket: CommandTicket;
    try { ticket = store.submit(emoji === undefined ? "readReaction" : "reaction", { ...scoped(wanted), entryId: entry.id, seq: entry.seq, ...(emoji === undefined ? {} : { emoji }) }); }
    catch (error) { return { id: localId(), target: entry, outcome: "notSent", message: String(error) }; }
    let runtimeId = ticket.id;
    try {
      const acceptance = await admitted(ticket);
      runtimeId = string(acceptance.runtimeId);
      if (!runtimeId) throw new Error("原生层未返回反应请求编号。");
      const result = await store.wait(state => {
        if (state.sessionId !== ticket.sessionId) return null;
        const row = array(object(state.snapshot).reactions).map(object).find(value => value.id === runtimeId);
        return row && row.pending === false && row.completion ? row : null;
      });
      if (result.generation !== String(wanted.epoch) || result.botId !== entry.botId || result.entryId !== entry.id || result.seq !== entry.seq) throw new Error("反应回执身份不匹配。");
      const completion = object(result.completion);
      const observed = object(completion.observation);
      const source = reactionSources[string(observed.source)];
      let observation: ReactionObservation | undefined;
      if (source && observed.botId === entry.botId && observed.entryId === entry.id && observed.seq === entry.seq && Number.isSafeInteger(observed.revision) && number(observed.revision, -1) >= 0
        && Array.isArray(observed.reactions) && observed.reactions.every(value => typeof value === "string")) observation = { target: { ...entry }, source, rev: number(observed.revision), reactions: observed.reactions as string[] };
      const classified = completion.outcome === "Succeeded" && !observation ? "unknown" : outcome(completion.outcome);
      if (classified !== "unknown") acknowledgements.set(`reaction:${runtimeId}`, { command: "ackReaction", id: runtimeId, recorded: () => !store.chatSession.reactionState(entry)?.pending && !store.chatSession.reactionState(entry)?.unknown });
      return { id: runtimeId, target: { ...entry }, outcome: classified, message: string(completion.detail), ...(observation ? { observation } : {}) };
    } catch (error) { return { id: runtimeId, target: { ...entry }, outcome: error instanceof NativeRefusal ? "notSent" : "unknown", message: String(error) }; }
  };
  const readBytes = async (wanted: ChatTarget, entry: EntryTarget, file: Attachment): Promise<Uint8Array> => {
    check(wanted);
    if (!fileCurrent(port, wanted, entry, file) || file.size <= 0 || file.size > 20 * 1024 * 1024) throw new Error("附件来源或大小无效。");
    const context = store.identity();
    const active = () => store.online() && store.identity() === context && fileCurrent(port, wanted, entry, file);
    const decode = (value: JsonObject, length: number) => {
      if (value.size !== file.size || string(value.data).length !== 4 * Math.ceil(length / 3)) throw new Error("附件内容长度不匹配。");
      const bytes = Buffer.from(string(value.data), "base64");
      if (bytes.length !== length || bytes.toString("base64") !== value.data) throw new Error("附件 base64 无效。");
      return bytes;
    };
    if (file.kind === "attachment") {
      if (wanted.threadId) throw new Error("当前原生模块尚未接通线程上传读取。");
      const value = object(await store.feature.read("readUpload", { botId: wanted.botId, entryId: entry.id, uploadId: file.id, name: file.name, size: file.size }));
      if (!active() || value.integrity !== "size-and-chunks-no-server-hash") throw new Error("附件上下文或完整性契约已变化。");
      return decode(value, file.size);
    }
    const bytes = new Uint8Array(file.size);
    const started = Date.now();
    for (let offset = 0; offset < file.size;) {
      if (!active() || Date.now() - started > 60_000) throw new Error("文件上下文已变化或读取超时。");
      const value = object(await store.feature.read("readFile", { botId: wanted.botId, entryId: entry.id, fileId: file.id, offset }));
      const source = object(value.target);
      if (!active() || value.integrity !== "chunk-only-verify-whole-file-sha256" || source.entryId !== entry.id || source.fileId !== file.id || source.offset !== offset || source.name !== file.name || source.size !== file.size || source.sha256 !== file.sha256) throw new Error("文件分块来源已变化。");
      const part = decode(value, Math.min(CHUNK, file.size - offset));
      bytes.set(part, offset); offset += part.length;
    }
    if (createHash("sha256").update(bytes).digest("hex") !== file.sha256) throw new Error("文件 SHA-256 校验失败。");
    return bytes;
  };
  const port: Conversation = {
    session: store.chatSession, target, messages,
    acknowledgeSavedDrafts: source => flush(source),
    bots: () => store.bots().map(bot => {
      const config = object(bot.config);
      return { id: string(bot.id), name: string(bot.name), online: store.online() && config.offline !== true && config.deleted !== true,
        description: string(config.description), avatarColor: string(config.avatarColor), avatarShape: string(config.avatarShape),
        ...(Array.isArray(config.skills) && config.skills.every(skill => typeof skill === "string") ? { skills: config.skills as string[] } : {}) };
    }),
    bot: () => port.bots().find(bot => bot.id === target()?.botId) ?? null,
    threads: () => store.bots().flatMap(bot => array(object(bot.config).work).map(object).filter(task => string(task.id) && string(task.thread)).map(task => ({ botId: string(bot.id), taskId: string(task.id), threadId: string(task.thread), title: string(task.title), status: string(task.status) }))),
    history: () => {
      const selected = target();
      const thread = !!selected?.threadId;
      if (selected) threadHistoryRevision();
      const historyGeneration = string(store.snapshot().historyGeneration);
      const threadPage = thread && selected ? threadHistory.status(selected, historyGeneration, liveMessages()) : null;
      const usableThreadGeneration = /^[0-9]{1,20}$/.test(historyGeneration);
      if (!thread) {
        mainHistoryRevision();
        const status = mainHistory.status(mainHistorySource(store.state(), liveMessages()));
        return { ...status, error: status.error || store.fault() };
      }
      return { loading: store.state().selecting === true,
        loadingOlder: threadPage?.loading === true,
        hasOlder: usableThreadGeneration && threadPage?.hasOlder === true,
        error: (threadPage?.error ?? "") || store.fault(),
        ...(!usableThreadGeneration ? { olderUnavailableReason: "Runtime 历史代次不可用，无法安全读取更早消息。" } : {}),
        refreshUnavailableReason: "当前线程不支持全量重新读取；可使用“加载更早消息”继续翻页。" };
    },
    activity: () => {
      const selected = target();
      const task = selected?.taskId ? array(object(store.bot().config).work).map(object).find(row => row.id === selected.taskId && row.thread === selected.threadId) : null;
      const status = selected?.threadId ? string(task?.status) : string(store.bot().status);
      const liveStatus = selected?.threadId ? ["working", "needsYou"] : ["working", "needsInput", "running", "responding"];
      const ownStream = !!selected && (!selected.threadId || !!task) && store.snapshot().responseBotId === (selected.threadId ?? selected.botId)
        && store.snapshot().responseState === "streaming";
      const working = !!selected && (liveStatus.includes(status) || ownStream);
      const talk = selected?.threadId ? task?.talk === true : null;
      const talkFiles = store.preparedChat && (!selected?.threadId || task?.talk === true && task.talkFiles === true);
      return { working, canStop: store.online() && working, talk, talkFiles, canQueueActions: store.preparedChat && talk !== false, ...(talk === false ? { readOnlyReason: task?.talk === false ? "此工作线程只读；Host 不允许回复。" : "尚无线程回复权限证据；草稿保留，等待当前线程权限。" } : {}) };
    },
    async send(wanted, text, files, reply) {
      try { check(wanted); } catch (error) { return notSent(wanted, String(error)); }
      if ((files.length || reply) && !store.preparedChat) return notSent(wanted, "当前原生模块尚未接通带附件或引用的发送，原草稿保留。");
      if (wanted.threadId && reply) return notSent(wanted, "Host 工作线程不支持引用回复，原草稿保留。");
      if (files.length && port.activity().talkFiles !== true) return notSent(wanted, "当前线程没有附件权限，原草稿保留。");
      if (store.chatSession.sendState(wanted).unknown || store.chatSession.sendState(wanted).failed || lanes.has(laneKey(wanted)) || sends.size + pendingSendCommands.size >= 64) return notSent(wanted, "此聊天有发送尚待确认、未处理的失败草稿，或保留的发送已达上限；本次未提交。");
      if (port.activity().talk === false) return notSent(wanted, "当前线程没有回复权限，本次未提交。");
      let ticket: CommandTicket;
      try { ticket = store.submit("send", { ...scoped(wanted), text, ...(files.length ? { files: files.map(file => file.id) } : {}), ...(reply ? { reply: { ...reply } } : {}) }); }
      catch (error) { return notSent(wanted, String(error)); }
      lanes.set(laneKey(wanted), ticket.id);
      const pending: PendingSendCommand = { target: { ...wanted }, ticket, source: store.chatSession.sendState(wanted).pending ? "chat" : "library" };
      const pendingId = sendCommandKey(ticket.id);
      pendingSendCommands.set(pendingId, pending);
      try {
        const acceptance = await admitted(ticket, true);
        const runtimeId = string(acceptance.runtimeId);
        if (!runtimeId) throw new Error("未收到原生发送编号。");
        const submission: SubmittedSend = { target: { ...wanted }, sessionId: ticket.sessionId, runtimeId, commandId: ticket.id, source: pending.source, captured: true };
        pendingSendCommands.delete(pendingId);
        sends.set(runtimeId, submission);
        sendCommandAliases.set(pendingId, runtimeId);
        return waitSend(submission);
      } catch (error) {
        if (error instanceof NativeRefusal) {
          pendingSendCommands.delete(pendingId);
          lanes.delete(laneKey(wanted));
          return { id: ticket.id, target: { ...wanted }, outcome: "notSent", message: String(error) };
        }
        return { id: pendingId, commandId: ticket.id, target: { ...wanted }, outcome: "unknown", message: `发送命令回执未确认；原请求仍保留，可核对且不会重发。${String(error)}` };
      }
    },
    async reviewSend(wanted, id) {
      const pending = pendingSendCommands.get(id);
      if (pending && sameTarget(pending.target, wanted)) {
        try {
          const acceptance = await store.complete(pending.ticket);
          if (acceptance.command !== pending.ticket.name || acceptance.generation !== pending.ticket.generation || !sameValue(acceptance.context, pending.ticket.context)) throw new Error("发送命令回执身份不匹配。");
          if (acceptance.ok === false) {
            store.acknowledge("ackCommand", pending.ticket.id);
            pendingSendCommands.delete(id);
            lanes.delete(laneKey(pending.target));
            return { id, commandId: pending.ticket.id, target: { ...pending.target }, outcome: "notSent", message: string(object(acceptance.error).message, "原生层未接受该发送；原草稿保留。") };
          }
          if (acceptance.ok !== true) throw new Error("发送命令结果仍未确认。");
          const runtimeId = string(acceptance.runtimeId);
          if (!runtimeId) throw new Error("原生层尚未提供发送回执编号。");
          const submission: SubmittedSend = { target: { ...pending.target }, sessionId: pending.ticket.sessionId, runtimeId, commandId: pending.ticket.id, source: pending.source, captured: true };
          pendingSendCommands.delete(id);
          sends.set(runtimeId, submission);
          sendCommandAliases.set(id, runtimeId);
          store.acknowledge("ackCommand", pending.ticket.id);
          return waitSend(submission);
        } catch (error) {
          return { id, commandId: pending.ticket.id, target: { ...pending.target }, outcome: "unknown", message: `原发送命令仍未确认；没有重新提交。${String(error)}` };
        }
      }
      const submission = sends.get(id) ?? sends.get(sendCommandAliases.get(id) ?? "");
      if (!submission || !sameTarget(submission.target, wanted)) return { id, target: wanted, outcome: "unknown", message: "无法确定原发送身份，未发起新请求。" };
      store.tick();
      const selected = target();
      if (submission.captured && sameTarget(selected, submission.target) && store.online() && submission.nonce) {
        const original = messages().find(entry => entry.kind === "user" && !entry.local && entry.data.clientNonce === submission.nonce);
        if (original) await store.command("confirmUnknownSend", { ...scoped(submission.target), entryId: original.id, id: submission.runtimeId });
      }
      return waitSend(submission);
    },
    async stop(wanted): Promise<ActionReceipt> {
      try { check(wanted); } catch (error) { return { id: localId(), target: wanted, outcome: "notSent", message: String(error) }; }
      if (stops.size >= 64) return { id: localId(), target: { ...wanted }, outcome: "notSent", message: "保留的停止请求已达上限；本次未提交。" };
      let ticket: CommandTicket;
      try { ticket = store.submit("stop", scoped(wanted)); } catch (error) { return { id: localId(), target: wanted, outcome: "notSent", message: String(error) }; }
      try {
        const acceptance = await admitted(ticket, true);
        const runtimeId = string(acceptance.runtimeId);
        if (!runtimeId) throw new Error("未收到停止请求编号。");
        const submission: SubmittedStop = { target: { ...wanted }, sessionId: ticket.sessionId, runtimeId };
        stops.set(runtimeId, submission);
        return waitStop(submission);
      } catch (error) { return { id: `command:${ticket.id}`, target: { ...wanted }, outcome: error instanceof NativeRefusal ? "notSent" : "unknown", message: String(error) }; }
    },
    async reviewStop(wanted, id) {
      const submission = stops.get(id);
      if (!submission || !sameTarget(submission.target, wanted)) return { id, target: { ...wanted }, outcome: "unknown", message: "无法确定原停止请求身份；未发起新的停止操作。" };
      store.tick();
      return waitStop(submission);
    },
    async loadOlder(wanted) {
      check(wanted);
      if (!wanted.threadId) {
        const source = mainHistorySource(store.state(), liveMessages());
        await mainHistory.load(source, (context, beforeSeq) => readMainHistoryPage((method, body) => store.feature.read(method, body), context, beforeSeq),
          () => store.online() && sameTarget(target(), wanted) && string(store.state().sessionId) === source.context.sessionId
            && string(store.snapshot().historyGeneration) === source.context.historyGeneration
            && string(object(object(store.snapshot().history).window).windowId) === source.context.windowId);
        return;
      }
      const historyGeneration = string(store.snapshot().historyGeneration);
      if (!/^[0-9]{1,20}$/.test(historyGeneration)) throw new Error("Runtime 历史代次不可用，未读取线程历史。");
      await threadHistory.load(wanted, historyGeneration, liveMessages(),
        (method, body) => store.feature.read(method, body),
        () => store.online() && sameTarget(target(), wanted) && string(store.snapshot().historyGeneration) === historyGeneration);
    },
    async refresh(wanted) {
      check(wanted);
      if (wanted.threadId) throw new Error("当前线程不能直接重新读取；可切回主聊天后重新打开此线程。");
      await store.command("select", { botId: wanted.botId });
    },
    async selectThread(wanted, thread) { check(wanted); if (thread) { if (thread.botId !== wanted.botId) throw new Error("线程所属 Bot 不匹配。"); await store.openThread({ botId: thread.botId, taskId: thread.taskId, threadId: thread.threadId }); } else await store.command("select", { botId: wanted.botId }); },
    async createThreadFromEntry(wanted, entry, expectedQuote, expectedRev, instruction) {
      try { check(wanted); } catch (error) { return { id: "", outcome: "notSent", message: String(error) }; }
      if (wanted.threadId) return { id: "", outcome: "notSent", message: "工作线程内不能再创建嵌套线程。" };
      const current = currentEntry(port, wanted, entry);
      if (!replyable(current)) return { id: "", outcome: "notSent", message: "只有当前用户消息或已完成的 Bot 消息可作为线程上下文。" };
      if (expectedRev !== undefined && current.rev !== expectedRev || threadContext(current).text !== expectedQuote) return { id: "", outcome: "notSent", message: "引用消息在确认期间发生变化，请重新打开创建窗口。" };
      const task = instruction.trim();
      if (!task) return { id: "", outcome: "notSent", message: "请先填写线程任务指令。" };
      const prompt = threadPrompt(entry.id, expectedQuote, task);
      if (!prompt) return { id: "", outcome: "notSent", message: "引用上下文或任务指令超过线程文本上限，未创建线程；请缩短任务指令。" };
      return store.startThread(wanted.botId, prompt);
    },
    async action(wanted, action) {
      const rejected = (message: string): ActionReceipt => ({ id: localId(), target: { ...wanted }, entry: { ...action.entry }, outcome: "notSent", message });
      try { check(wanted); } catch (error) { return rejected(String(error)); }
      const current = currentEntry(port, wanted, action.entry);
      if (!store.preparedChat || !current || !actionAllowed(port, wanted, action, store.online())) return rejected("消息或操作权限已变化，本次未提交。");
      if (action.kind === "permission" && current.data.connectionRequest != null) return rejected("连接审批需要远程身份确认，不能从普通消息通道提交。");
      const method = action.kind === "permission" ? "respondPermission" : action.kind === "decision" ? "respondDecision" : action.kind;
      const body: JsonObject = { botId: wanted.botId, ...(wanted.taskId ? { taskId: wanted.taskId } : {}), entryId: action.entry.id, seq: action.entry.seq,
        ...(current.rev !== undefined ? { expectedRev: current.rev } : {}), ...(action.kind === "permission" ? { optionId: action.optionId } : action.kind === "decision" ? { option: action.choice } : {}) };
      const result = await store.feature.mutate(method, body, action.kind === "permission" ? "答复权限请求" : action.kind === "decision" ? "答复选择请求" : action.kind === "steer" ? "现在处理排队消息" : "撤回排队消息");
      return { ...result, id: result.id || localId(), target: { ...wanted }, entry: { ...action.entry } };
    },
    react: (wanted, entry, emoji) => reaction(wanted, entry, emoji),
    readReactions: (wanted, entry) => reaction(wanted, entry),
    stageUpload: (wanted, file) => stageChatUpload(store, wanted, file, target),
    discardUpload: (wanted, upload) => discardChatUpload(store, wanted, upload, target),
    sharedFiles: wanted => sameTarget(target(), wanted) ? messages().flatMap(entry => entryFiles(entry).filter(file => file.kind === "shared").map(file => ({ entry: entryTarget(entry), file }))) : [],
    openArtifact(wanted, entry) {
      const current = currentEntry(port, wanted, entry);
      if (wanted.threadId || !current || !openLibraryArtifact(store.feature, current)) return false;
      store.page.set("library");
      return true;
    },
    async readAttachment(wanted, entry, file): Promise<FilePreview> {
      const bytes = await readBytes(wanted, entry, file);
      if (/\.(png|jpe?g|gif|webp)$/i.test(file.name)) { const image = dimensions(bytes); return { target: { ...entry }, fileId: file.id, verified: true, kind: "image", src: `data:${image.mime};base64,${Buffer.from(bytes).toString("base64")}` }; }
      if (file.kind !== "shared" || !/\.(txt|md|json|csv|tsv|log|js|ts|tsx|jsx|rs|py|sh|css|html|xml|yml|yaml|toml)$/i.test(file.name)) throw new Error("当前仅提供位图与可校验 Bot 文本文件的预览。");
      const limit = Math.min(bytes.length, 128 * 1024);
      return { target: { ...entry }, fileId: file.id, verified: true, kind: "text", text: new TextDecoder().decode(bytes.subarray(0, limit)), truncated: limit < bytes.length };
    },
  };
  effect(() => {
    const selected = target();
    const receipts = array(store.snapshot().sendReceipts).map(object);
    const sessionId = string(store.state().sessionId);
    untracked(() => {
      if (!selected) return;
      for (const receipt of receipts) {
        const id = string(receipt.id);
        if (!id || receipt.botId !== (selected.threadId ?? selected.botId) || !["Sending", "Unknown", "Sent"].includes(string(receipt.outcome)) || sends.has(id) || acknowledged.has(id)) continue;
        if ([...pendingSendCommands.values()].some(pending => laneKey(pending.target) === laneKey(selected))) continue;
        const submission: SubmittedSend = { target: { ...selected }, sessionId, runtimeId: id, nonce: string(receipt.nonce), source: "chat", captured: false };
        sends.set(id, submission);
        lanes.set(laneKey(selected), id);
        store.chatSession.retainUnconfirmed(selected, receipt.outcome === "Sent" ? terminalSend(submission, receipt) : { id, target: { ...selected }, nonce: submission.nonce, outcome: "unknown", message: "恢复的原生发送回执；不会自动重发。" });
      }
    });
  });
  return port;
}

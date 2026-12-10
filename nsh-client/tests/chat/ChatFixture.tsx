import { batch, mount, signal, Text, View } from "nsh";
import { Button } from "../../src/ui/Button";
import { ChatPage } from "../../src/features/chat/ChatPage";
import type { ChatEntry, ChatTarget, ComposerAccessoryContext, Conversation, DraftInsertion, ReactionResult } from "../../src/features/chat/contracts";
import type { FeatureClient, Json, JsonObject } from "../../src/features/contracts";
import { ChatSession, entryTarget, laneKey } from "../../src/features/chat/session";
import { entryFiles, threadContext, threadPrompt } from "../../src/features/chat/model";
import { actionReceipt, decision, message, permission, sendReceipt, targetA, targetB, threadOne, threadTwo } from "./harness";

const paragraph = "这是一段用于真实 TSX 渲染验收的长中文内容。正常宽度和窄窗口都应该自然换行，发送按钮与多行输入仍然可操作，引用和附件不得串到其他会话。";
const mainMessages: ChatEntry[] = [
  { ...message("long-message"), seq: 1, text: `${paragraph.repeat(5)}\n\n\`\`\`typescript\nconst message = \"${"long-code-token-".repeat(18)}\";\n\`\`\``, data: { final: true, author: "bot-a" } },
  { ...permission(), seq: 2 },
  { ...decision(), seq: 3 },
  { ...message("file-message"), seq: 4, text: "附件展示", data: { final: true, author: "bot-a", attachments: [
    { id: "fixture-file", name: "中文长文件名-布局验收.txt", size: 24 },
    { id: "fixture-image", name: "fixture.png", size: 68, type: "image/png" },
  ] } },
  { ...message("queue-message"), seq: 5, kind: "user", text: "等待执行的消息", data: { status: "queued" } },
  { ...message("latest-message"), seq: 6, text: "最后一条可引用消息", data: { final: true, author: "bot-a", reactions: ["👍"], replyTo: { id: "older-message", author: "bot-a", text: "更早的历史消息" } } },
];

function Fixture() {
  const target = signal<ChatTarget>({ ...targetA });
  const messages = signal<ChatEntry[]>(mainMessages);
  const online = signal(true);
  const groupMode = signal(false);
  const groupOwner = signal("bot-a");
  const agentCommands = signal<Json | undefined>(undefined);
  const working = signal(false);
  const filesAllowed = signal(true);
  const hasOlder = signal(true);
  const olderMode = signal<"normal" | "noProgress" | "endless">("normal");
  const olderReads = signal(0);
  const holdOlder = signal(false);
  let releaseOlder: (() => void) | null = null;
  const dispatch = signal("");
  const notice = signal("");
  const recognition = signal("假识别 fixture，未调用 Speech/麦克风");
  let captured: { context: ComposerAccessoryContext; ticket: DraftInsertion } | null = null;
  const session = new ChatSession();
  const move = (next: ChatTarget) => batch(() => {
    target.set({ ...next, epoch: target().epoch + 1 });
    const owner = next.threadId ?? next.botId;
    messages.set(next.taskId ? next.threadId === "thread-1" ? [
      { ...message("thread-host-brief", owner), seq: 1, kind: "user", text: "", data: { from: "host", text: "线程启动时由 Host 提供的初始任务说明。" } },
      { ...message("thread-host-update", owner), seq: 2, kind: "user", text: "", data: { from: "host", text: "后续 Host 补充说明以引用样式显示。" } },
      { ...message(`message-${next.taskId}`, owner), seq: 3, text: `工作 ${next.taskId}` },
    ] : [{ ...message(`message-${next.taskId}`, owner), text: `工作 ${next.taskId}` }] : next.botId === "bot-a" ? mainMessages : [message("message-b", "bot-b")]);
  });
  const client: FeatureClient = {
    online: () => online(), botId: () => target().botId, botConfig: (): JsonObject => {
      const config: JsonObject = groupMode()
      ? { id: groupOwner(), kind: "group", members: ["bot-a", "bot-b"] }
        : { id: target().botId, kind: "agent", skills: ["pdf"] };
      const commands = agentCommands();
      if (commands !== undefined) config.agentCommands = commands;
      return config;
    },
    read: async method => {
      if (method === "skills") return { items: [{ id: "pdf", name: "PDF guide", description: "Read PDF documents" }, { id: "unused", name: "Unused skill", description: "Not enabled" }] };
      throw new Error("fixture 不调用真实读取 API");
    },
    mutate: async () => { throw new Error("fixture 不调用真实变更 API"); },
    notify: value => notice.set(value),
  };
  const conversation: Conversation = {
    session, target: () => target(), bots: () => [
      { id: "bot-a", name: "Ada Lovelace", online: online(), description: "Fixture 分析 Bot", avatarColor: "violet", avatarShape: "squircle", skills: [] },
      { id: "bot-b", name: "Alan Turing", online: online(), description: "Fixture 编码 Bot", avatarColor: "blue", avatarShape: "hex", skills: ["pdf"] },
    ],
    bot: () => ({ id: target().botId, name: target().botId === "bot-a" ? "Ada Lovelace" : "Alan Turing", online: online() }),
    messages: () => messages(),
    threads: () => [threadOne, threadTwo].map(row => ({ botId: row.botId, taskId: row.taskId!, threadId: row.threadId!, title: row.taskId === "task-1" ? "可回复任务" : "只读任务", status: "working" })),
    history: () => ({ loading: false, loadingOlder: false, hasOlder: !target().threadId && hasOlder(), error: "",
      ...(target().threadId ? { olderUnavailableReason: "工作线程的更早历史分页尚未接入；此处仅显示 Host 当前提供的已载入记录。",
        refreshUnavailableReason: "当前线程不能直接重新读取；可切回主聊天后重新打开此线程。" } : {}) }),
    activity: () => ({ working: working(), canStop: working(), talk: target().taskId !== "task-2", talkFiles: target().taskId !== "task-2" && filesAllowed(), canQueueActions: true }),
    send: async (owner, text, files, reply) => {
      dispatch.set(JSON.stringify({ operation: "send", owner, text, files, reply }));
      const seq = Math.max(0, ...messages().map(row => row.seq)) + 1;
      messages.update(rows => [...rows, { ...message(`sent-${seq}`, owner.threadId ?? owner.botId), seq, kind: "user", text, data: { status: "sent", ...(reply ? { replyTo: { id: reply.id, author: reply.author, text: reply.text, ...(reply.part ? { part: true } : {}), ...(reply.artifact ? { artifact: reply.artifact } : {}) } } : {}) } }]);
      return sendReceipt(owner);
    },
    reviewSend: async (owner, id) => sendReceipt(owner, "unknown", id),
    stop: async owner => { dispatch.set(JSON.stringify({ operation: "stop", owner })); working.set(false); return actionReceipt(owner); },
    loadOlder: async owner => {
      if (!hasOlder()) return;
      const read = olderReads() + 1;
      olderReads.set(read);
      dispatch.set(`history-read:${read}`);
      if (holdOlder()) await new Promise<void>(resolve => { releaseOlder = resolve; });
      if (target().botId !== owner.botId || target().epoch !== owner.epoch || target().threadId !== owner.threadId) return;
      if (olderMode() === "noProgress") return;
      if (olderMode() === "normal") hasOlder.set(false);
      const targetPage = olderMode() === "normal" && read === 1;
      messages.update(rows => [{ ...message(targetPage ? "older-message" : `history-page-${read}`, owner.threadId ?? owner.botId), seq: Math.max(0, 6 - read), text: targetPage ? "更早的历史消息" : `历史页 ${read}` }, ...rows]);
    },
    refresh: async () => { dispatch.set("refreshed"); },
    selectThread: async (_owner, thread) => move(thread ? { botId: thread.botId, taskId: thread.taskId, threadId: thread.threadId, epoch: 0 } : { botId: target().botId, epoch: 0 }),
    createThreadFromEntry: async (owner, entry, quote, revision, instruction) => {
      const current = messages().find(row => row.botId === entry.botId && row.id === entry.id && row.seq === entry.seq);
      if (!current || revision !== current.rev || quote !== threadContext(current).text) return { id: "fixture-thread", outcome: "notSent", message: "引用消息已变化。" };
      dispatch.set(JSON.stringify({ operation: "createThreadFromEntry", owner, entry, quote, revision, instruction, prompt: threadPrompt(entry.id, quote, instruction) }));
      return { id: "fixture-thread", outcome: "succeeded", message: "fixture 已创建线程" };
    },
    action: async (owner, action) => { dispatch.set(JSON.stringify({ operation: action.kind, owner, action })); return actionReceipt(owner, action.entry); },
    react: async (_owner, entry, emoji): Promise<ReactionResult> => {
      dispatch.set(JSON.stringify({ operation: "react", entry, emoji }));
      const original = messages().find(row => row.id === entry.id)!;
      const previous = Array.isArray(original.data.reactions) ? original.data.reactions as string[] : [];
      const reactions = previous.includes(emoji) ? previous.filter(value => value !== emoji) : [...previous, emoji];
      const rev = (original.rev ?? 0) + 1;
      messages.update(rows => rows.map(row => row.id === entry.id ? { ...row, rev, data: { ...row.data, reactions } } : row));
      return { id: "fixture-reaction", target: entry, outcome: "succeeded", message: "fixture canonical response", observation: { target: entry, rev, reactions, source: "canonical" } };
    },
    readReactions: async (_owner, entry) => ({ id: "fixture-read", target: entry, outcome: "notSent", message: "fixture 未模拟 Host 核对能力" }),
    stageUpload: async (_owner, file) => ({ id: `fixture-upload-${file.name}`, name: file.name, size: file.size, type: file.type }),
    sharedFiles: () => messages().flatMap(row => entryFiles(row).filter(file => file.kind === "shared").map(file => ({ entry: entryTarget(row), file }))),
    readAttachment: async (_owner, entry, file) => file.name.endsWith(".png")
      ? { target: entry, fileId: file.id, verified: true, kind: "image", src: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/6WkAAAAASUVORK5CYII=" }
      : { target: entry, fileId: file.id, verified: true, kind: "text", text: "fixture 附件内容，非真实 Host 下载。" },
  };
  return <View class="min-w-0 min-h-0 flex-1 bg-background">
    <Text class="text-xs text-muted-foreground">隔离 TSX fixture · 无 Host、系统 picker 或剪贴板调用</Text>
    <View class="flex-row flex-wrap gap-1 p-2">
      <Button label="Fixture Bot A" onPress={() => move(targetA)} />
      <Button label="Fixture Handoff" onPress={() => messages.update(rows => [...rows, { ...message("handoff-notice"), seq: Math.max(0, ...rows.map(row => row.seq)) + 1, kind: "notice", text: "", data: { handoff: { status: "sent", text: "Carry the investigation notes and open questions." } } }])} />
      <Button label="Fixture Agent switch" onPress={() => messages.update(rows => [...rows, { ...message("switch-notice"), seq: Math.max(0, ...rows.map(row => row.seq)) + 1, kind: "notice", text: "Agent fallback", data: { agentSwitch: { from: "claude", to: "codex", back: false, reason: "error", resetsAt: null, carried: "Continue from the verified state.", manual: true, state: "handedOff", fromName: "Claude Work", toName: "Codex" } } }])} />
      <Button label="Fixture 群聊" onPress={() => { groupOwner.set("bot-a"); groupMode.set(true); move(targetA); }} />
      <Button label="Fixture Agent commands" onPress={() => agentCommands.set([{ name: "review", description: "Review these changes", hint: "Inspect first", privateValue: "must not display" }, { name: "refactor", description: "Refactor code" }])} />
      <Button label="Fixture invalid Agent commands" onPress={() => agentCommands.set([{ name: "review", description: "Valid prefix" }, { name: "broken", description: 5 }])} />
      <Button label="Fixture Bot B" onPress={() => move(targetB)} />
      <Button label="Fixture 线程一" onPress={() => move(threadOne)} />
      <Button label="Fixture 只读线程" onPress={() => move(threadTwo)} />
      <Button label="Fixture 仅文字" onPress={() => filesAllowed.set(false)} />
      <Button label="Fixture 无更早页" onPress={() => hasOlder.set(false)} />
      <Button label="Fixture 历史无进展" onPress={() => olderMode.set("noProgress")} />
      <Button label="Fixture 历史持续有页" onPress={() => olderMode.set("endless")} />
      <Button label="Fixture 暂停历史读取" onPress={() => holdOlder.set(true)} />
      <Button label="Fixture 释放历史读取" onPress={() => { holdOlder.set(false); releaseOlder?.(); releaseOlder = null; }} />
      <Button label="Fixture 流式与队列" onPress={() => { working.set(true); messages.update(rows => [...rows.filter(row => row.id !== "streaming"), { ...message("streaming", target().threadId ?? target().botId), seq: 100, text: "正在流式输出", data: { final: false } }]); }} />
      <Button label="Fixture 追加流式" onPress={() => messages.update(rows => rows.map(row => row.id === "streaming" ? { ...row, rev: (row.rev ?? 0) + 1, text: `${row.text}\n${paragraph}` } : row))} />
      <Button label="Fixture 离线" onPress={() => online.set(!online())} />
    </View>
    <ChatPage client={client} conversation={conversation} composerAccessory={context => <View class="flex-row flex-wrap items-center gap-1">
      <Button label="Fixture 捕获听写草稿" testID="fixture-dictation-capture" disabled={context.disabled()} onPress={() => {
        const ticket = context.capture();
        if (ticket) { captured = { context, ticket }; recognition.set("captured: 假识别数据，未启动麦克风"); }
      }} />
      <Button label="Fixture 假识别完成" testID="fixture-dictation-complete" onPress={() => {
        const accepted = captured?.context.append(captured.ticket, "假识别文本");
        recognition.set(accepted ? "accepted: 假识别文本" : "rejected: 假识别文本已保留，未写入");
      }} />
      <Text testID="fixture-draft-revision" class="text-xs">revision:{context.getDraft().revision}</Text>
    </View>} />
    <Text testID="fixture-lane" class="text-xs">{laneKey(target())}</Text>
    <Text testID="fixture-dispatch" class="text-xs">{dispatch()}</Text>
    <Text testID="fixture-history-reads" class="text-xs">history-reads:{olderReads()}</Text>
    <Text testID="fixture-notice" class="text-xs">{notice()}</Text>
    <Text testID="fixture-recognition" class="text-xs">{recognition()}</Text>
  </View>;
}

mount(Fixture);

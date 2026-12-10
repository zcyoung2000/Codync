import { Clipboard, Image, keymap, List, Picker, Scroll, Text, View, cleanup, computed, effect, signal, type InputRef, type JSX, type ListRef } from "nsh";
import { Input } from "nsh/base";
import * as fileSystem from "fs/promises";
import type { FeatureClient } from "../contracts";
import { array, object, string } from "../contracts";
import { Button } from "../../ui/Button";
import { Badge, Card, Empty, Markdown } from "../../ui/Content";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { Select } from "../../ui/Select";
import type { Attachment, ChatEntry, ChatTarget, ComposerAccessoryContext, Conversation, EntryAction, EntryTarget, FilePreview } from "./contracts";
import { actionAllowed, currentEntry, entryKey, entryTarget, laneKey, MAX_FILE_BYTES, MAX_FILES, ownAnswerAllowed, replyable, sameTarget, saveFileKey } from "./session";
import { canCopy, copyText, decisionChoices, entryFiles, fileCurrent, fileKey, formatSize, messageLabel, permissionOptions, PreviewRequest, previewValid, QUICK_REACTIONS, statusLabel, threadContext, threadItems, threadKey, timeline } from "./model";
import { copyChatText, copyVerifiedImage } from "./copy-image";
import { readGrantedFiles } from "./uploads";
import { createComposerAccessory } from "./accessory";
import { mentionMenuAction, mentionSuggestions, returnMentions, withMention } from "./mentions";
import { installedSkills, slashCommandReturnPicks, slashSuggestions, withSlashCommand } from "./slash-commands";
import { BOT_AVATAR_COLORS } from "../bots/avatar";
import { FindBar } from "./FindBar";
import { createRead } from "../requests";
import { transferNotice } from "./handoff";

export interface ChatPageProps {
  client: FeatureClient;
  conversation: Conversation;
  composerAccessory?: (context: ComposerAccessoryContext) => JSX.Element;
}

interface PaneProps extends ChatPageProps {
  target: ChatTarget;
  pulse(): number;
  skills?(): { id: string; name: string; description: string }[];
}

interface FileRequest {
  entry: EntryTarget;
  file: Attachment;
}

interface PreviewState {
  request: FileRequest;
  busy: boolean;
  value?: FilePreview;
  error: string;
}

interface RowProps extends PaneProps {
  entry: ChatEntry;
  queue?: boolean;
  findActive?: boolean;
  toldEntryId: () => string | null;
  onPreview: (request: FileRequest) => void;
  preview: () => PreviewState | null;
  onClosePreview: () => void;
  onCopyImage: (state: PreviewState) => void;
  onQuoteJump: (id: string) => void;
  onNewThread: (entry: EntryTarget) => void;
}

function run(client: FeatureClient, operation: () => unknown): void {
  try { void Promise.resolve(operation()).catch(reason => client.notify(String(reason))); }
  catch (reason) { client.notify(String(reason)); }
}

export function ChatPage(props: ChatPageProps) {
  const revision = signal(0);
  cleanup(props.conversation.session.subscribe(() => revision.update(value => value + 1)));
  return <View testID="chat-page" class="min-w-0 min-h-0 flex-1 bg-background">
    <If when={!props.conversation.target()}><Empty title="选择一个聊天" description="选择 Bot 或工作线程后继续。" /></If>
    <Each of={props.conversation.target() ? [props.conversation.target()!] : []} key={target => `${laneKey(target)}:${target.epoch}`}>
      {target => <ConversationPane client={props.client} conversation={props.conversation} composerAccessory={props.composerAccessory} target={target()} pulse={() => revision()} />}
    </Each>
  </View>;
}

function ConversationPane(props: PaneProps) {
  const target = { ...props.target };
  const port = props.conversation;
  const skills = createRead(props.client, "skills", () => props.client.online() ? {} : null);
  const getSkills = () => installedSkills(skills.value());
  const session = () => { props.pulse(); return port.session; };
  const rows = computed(() => timeline(port.messages(), port.activity().working));
  const toldEntryId = computed(() => target.threadId
    ? rows().messages.find(entry => entry.botId === target.threadId && entry.kind === "user" && entry.data.from === "host")?.id ?? null
    : null);
  const paging = signal(false);
  const refreshing = signal(false);
  const switching = signal(false);
  const error = signal("");
  const awayFromEnd = signal(false);
  const sharedOpen = signal(false);
  const findOpen = signal(false);
  const findFocus = signal(0);
  const findEntry = signal<string | null>(null);
  const preview = signal<PreviewState | null>(null);
  const newThread = signal<{ entry: EntryTarget; quote: string; rev?: number; truncated: boolean } | null>(null);
  const previewRequest = new PreviewRequest();
  let list: ListRef | undefined;
  let alive = true;
  let quoteJumpRequest = 0;
  let lastUserMessageKey = rows().messages.at(-1)?.kind === "user" ? entryKey(entryTarget(rows().messages.at(-1)!)) : null;
  cleanup(() => { alive = false; quoteJumpRequest++; previewRequest.cancel(); });
  effect(() => port.session.reconcile(port.messages()));
  effect(() => {
    const latest = rows().messages.at(-1);
    if (latest?.kind !== "user") return;
    const key = entryKey(entryTarget(latest));
    if (lastUserMessageKey === key) return;
    lastUserMessageKey = key;
    awayFromEnd.set(false);
    list?.scrollToEnd({ animated: false });
  });
  const openFind = () => { findOpen.set(true); findFocus.update(value => value + 1); };
  keymap.bind("mod+f", openFind);

  const report = (reason: unknown) => { if (alive && sameTarget(port.target(), target)) error.set(String(reason)); };
  const loadOlder = async (explicit = false) => {
    const history = port.history();
    if (!sameTarget(port.target(), target) || !props.client.online() || paging() || history.loading || history.loadingOlder || !history.hasOlder || (!explicit && (!!error() || !!history.error))) return;
    paging.set(true);
    if (explicit) error.set("");
    try { await port.loadOlder(target); } catch (reason) { report(reason); }
    finally { if (alive) paging.set(false); }
  };
  const refresh = async () => {
    if (!sameTarget(port.target(), target) || !props.client.online() || refreshing() || port.history().loading || port.history().refreshUnavailableReason) return;
    refreshing.set(true);
    error.set("");
    try { await port.refresh(target); } catch (reason) { report(reason); }
    finally { if (alive) refreshing.set(false); }
  };
  const selectThread = async (value: string | null) => {
    if (!sameTarget(port.target(), target) || switching() || value === null) return;
    const thread = value === "main" ? null : port.threads().find(row => row.botId === target.botId && threadKey(row) === value);
    if (thread === undefined) return;
    switching.set(true);
    try { await port.selectThread(target, thread); } catch (reason) { report(reason); }
    finally { if (alive) switching.set(false); }
  };
  const openPreview = async (request: FileRequest) => {
    if (!props.client.online() || !sameTarget(port.target(), target) || !fileCurrent(port, target, request.entry, request.file)) return;
    sharedOpen.set(false);
    const pending = { request, busy: true, error: "" };
    preview.set(pending);
    try {
      const value = await previewRequest.read(port, target, request.entry, request.file);
      if (alive && preview() === pending) preview.set(value ? { request, busy: false, value, error: "" } : null);
    } catch (reason) {
      if (alive && preview() === pending && sameTarget(port.target(), target)) preview.set({ request, busy: false, error: String(reason) });
    }
  };
  const closePreview = () => { previewRequest.cancel(); preview.set(null); };
  const copyPreviewImage = (state: PreviewState | null = preview()) => {
    if (!state?.value || state.value.kind !== "image") return;
    void copyVerifiedImage(state.value, state.request.entry, state.request.file,
      () => alive && preview() === state && sameTarget(port.target(), target) && props.client.online() && fileCurrent(port, target, state.request.entry, state.request.file),
      src => Clipboard.writeImage(src))
      .then(copied => { if (alive && preview() === state) props.client.notify(copied ? "已复制图片。" : "图片复制已取消：目标已变化或被更新的复制操作覆盖。因系统尚未确认剪贴板写入，请勿视为已复制。"); })
      .catch(reason => { if (alive && preview() === state) props.client.notify(`复制图片未完成：${String(reason)}`); });
  };
  const jumpToQuote = async (id: string) => {
    const request = ++quoteJumpRequest;
    if (!sameTarget(port.target(), target)) return;
    for (let page = 0; page < 20; page++) {
      if (!alive || request !== quoteJumpRequest || !sameTarget(port.target(), target)) return;
      const index = rows().messages.findIndex(entry => entry.id === id);
      if (index >= 0) {
        list?.scrollToIndex({ index, viewPosition: 0.5, animated: false });
        return;
      }
      const history = port.history();
      if (error() || history.error) { props.client.notify("引用消息仍未载入；请先重试历史读取。"); return; }
      if (!history.hasOlder) { props.client.notify("引用消息不在可读取的历史范围内。"); return; }
      if (paging() || history.loading || history.loadingOlder) { props.client.notify("历史读取正在进行；完成后可再次打开引用。"); return; }
      const before = rows().messages.length;
      await loadOlder(true);
      if (!alive || request !== quoteJumpRequest || !sameTarget(port.target(), target)) return;
      if (error() || port.history().error) { props.client.notify("引用消息读取失败；请先重试历史读取。"); return; }
      if (rows().messages.length <= before && !rows().messages.some(entry => entry.id === id) && port.history().hasOlder) { props.client.notify("历史读取未返回新消息；引用跳转已停止。"); return; }
    }
    if (alive && request === quoteJumpRequest && sameTarget(port.target(), target)) props.client.notify("引用消息较早；已达到本次自动读取页数上限，请手动继续加载。");
  };
  const openNewThread = (entry: EntryTarget) => {
    if (target.threadId || !port.createThreadFromEntry) return;
    const current = currentEntry(port, target, entry);
    if (!replyable(current)) return;
    const quote = threadContext(current);
    newThread.set({ entry: { ...entry }, quote: quote.text, ...(current.rev !== undefined ? { rev: current.rev } : {}), truncated: quote.truncated });
  };
  const paneProps = { client: props.client, conversation: port, target, pulse: () => props.pulse(), composerAccessory: props.composerAccessory,
    skills: getSkills, preview: () => preview(), onClosePreview: closePreview, onCopyImage: copyPreviewImage, toldEntryId: () => toldEntryId() };
  return <View testID="chat-conversation" accessibilityLabel={target.threadId ? "工作线程聊天" : "Bot 聊天"} class="min-h-0 min-w-0 flex-1 pb-[env(keyboard-inset-height)]">
    <View class="flex-row flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-2">
      <View class="min-w-0 flex-1 gap-1">
        <Text role="header" class="text-base font-semibold text-foreground">{port.bot()?.name ?? target.botId}</Text>
        <If when={target.threadId || port.threads().some(thread => thread.botId === target.botId)}>
          <Select label="聊天目标" value={target.taskId && target.threadId ? threadKey({ botId: target.botId, taskId: target.taskId, threadId: target.threadId }) : "main"}
            items={threadItems(port.threads(), target.botId)} disabled={switching()} onChange={value => { void selectThread(value); }} />
        </If>
      </View>
      <Badge text={props.client.online() && port.bot()?.online ? "在线" : "离线 · 草稿保留"} />
      <Button label="查找会话" iconOnly variant="ghost" onPress={openFind} testID="chat-find-open"><Icon name="search" /></Button>
      <Button label="共享文件" variant="ghost" onPress={() => sharedOpen.set(true)} testID="chat-shared-files"><Icon name="folder" /></Button>
      <Button label="刷新消息" variant="ghost" busy={refreshing()} disabled={!props.client.online() || refreshing() || port.history().loading || !!port.history().refreshUnavailableReason}
        onPress={() => { void refresh(); }} testID="chat-refresh"><Icon name="refresh" /></Button>
    </View>
    <If when={port.history().olderUnavailableReason || port.history().refreshUnavailableReason}><View class="gap-1 border-b border-border px-4 py-2">
      <If when={port.history().olderUnavailableReason}><Text testID="chat-thread-history-limit" role="summary" class="text-xs text-muted-foreground">{port.history().olderUnavailableReason}</Text></If>
      <If when={port.history().refreshUnavailableReason}><Text role="summary" class="text-xs text-muted-foreground">{port.history().refreshUnavailableReason}</Text></If>
    </View></If>
    <If when={findOpen()}><FindBar entries={() => rows().messages} focusKey={findFocus()} onClose={() => { findOpen.set(false); findEntry.set(null); }} onMatch={(match, scroll) => {
      findEntry.set(match?.entry ?? null);
      if (scroll && match) {
        const index = rows().messages.findIndex(entry => entryKey(entryTarget(entry)) === match.entry);
        if (index >= 0) list?.scrollToIndex({ index, viewPosition: 0.5, animated: false });
      }
    }} /></If>
    <If when={!!error() || !!port.history().error}>
      <View role="alert" class="flex-row flex-wrap items-center gap-2 border-b border-border px-4 py-2">
        <Text class="min-w-0 flex-1 text-sm text-destructive">{error() || port.history().error}</Text>
        <Button label={target.threadId || port.history().olderError ? "重试加载更早消息" : "重试读取"}
          disabled={!props.client.online() || (target.threadId || port.history().olderError ? paging() || !port.history().hasOlder : refreshing() || !!port.history().refreshUnavailableReason)}
          onPress={() => { if (target.threadId || port.history().olderError) void loadOlder(true); else void refresh(); }} />
      </View>
    </If>
    <If when={port.history().loading}><Text testID="chat-history-loading" class="px-4 py-2 text-sm text-muted-foreground">正在加载聊天记录…</Text></If>
    <If when={session().actionCapacityReached()}><Text role="alert" class="border-b border-border px-4 py-2 text-sm text-destructive">已保留 128 项待确认的消息操作；后续审批、排队操作、停止和保存已暂停。原回执与防重锁继续保留，普通刷新不会确认这些操作。</Text></If>
    <List ref={list} testID="chat-messages" accessibilityLabel="聊天消息" each={rows().messages} keyExtractor={entry => entryKey(entryTarget(entry))}
      estimatedItemSize={96} alignment="bottom" maintainVisibleContentPosition={{ autoscrollToBottomThreshold: 48 }}
      keyboardDismissMode="interactive" keyboardShouldPersistTaps="handled" class="min-h-0 min-w-0 flex-1" contentClass="px-4 py-3 gap-3"
      onLoadMoreAtStart={() => { void loadOlder(); }} loadMoreAtStartThreshold={0.4}
      onScroll={event => awayFromEnd.set(event.contentSize.height - event.size.height - event.offset.y > 80)}
      header={<If when={port.history().hasOlder || port.history().loadingOlder || paging()}>
        <View class="items-center py-2"><Button label={port.history().loadingOlder || paging() ? "正在加载更早消息…" : "加载更早消息"}
          busy={port.history().loadingOlder || paging()} disabled={!props.client.online() || port.history().loadingOlder || paging()}
          onPress={() => { void loadOlder(true); }} testID="chat-load-older" /></View>
      </If>}
      empty={<If when={!port.history().loading}><Empty title="暂无已载入消息" description="可以读取记录、发送文字或添加附件。" /></If>}
      footer={<If when={port.activity().working}><Text testID="chat-working" class="py-2 text-sm text-muted-foreground">Bot 正在工作…</Text></If>}
    >{entry => <MessageRow {...paneProps} entry={entry()} findActive={findEntry() === entryKey(entryTarget(entry()))} onPreview={request => { void openPreview(request); }} onQuoteJump={jumpToQuote} onNewThread={openNewThread} />}</List>
    <If when={awayFromEnd()}><View class="items-end px-4 py-1"><Button label="回到最新消息" variant="secondary" testID="chat-latest" onPress={() => list?.scrollToEnd({ animated: false })} /></View></If>
    <If when={rows().queue.length > 0}>
      <View class="max-h-48 border-t border-border bg-muted px-4 py-2">
        <Text class="text-xs font-medium text-muted-foreground">{rows().queue.length} 条消息等待执行</Text>
        <List testID="chat-queue" accessibilityLabel="排队消息" each={rows().queue} keyExtractor={entry => entryKey(entryTarget(entry))}
          estimatedItemSize={72} class="min-h-16 max-h-36" contentClass="gap-2 py-2">
          {entry => <MessageRow {...paneProps} entry={entry()} queue onPreview={request => { void openPreview(request); }} onQuoteJump={jumpToQuote} onNewThread={openNewThread} />}
        </List>
      </View>
    </If>
    <Composer {...paneProps} />
    <If when={newThread()}>{request => <CreateThreadFromMessage client={props.client} conversation={port} target={target}
      entry={request().entry} quote={request().quote} revision={request().rev} truncated={request().truncated} onClose={() => newThread.set(null)} />}</If>
    <Dialog title="聊天共享文件" open={sharedOpen()} onOpenChange={open => sharedOpen.set(open)} footer={<Button label="关闭" onPress={() => sharedOpen.set(false)} />}>
      <List testID="chat-shared-file-list" each={port.sharedFiles(target)} keyExtractor={row => `${entryKey(row.entry)}:${fileKey(row.file)}`}
        estimatedItemSize={76} class="min-h-24 max-h-96" contentClass="gap-2"
        empty={<Text class="text-sm text-muted-foreground">当前已载入的聊天没有共享文件。</Text>}>
        {row => <AttachmentRow {...paneProps} entry={row().entry} file={row().file} onPreview={request => { void openPreview(request); }} />}
      </List>
    </Dialog>
    <Dialog title={preview()?.request.file.name ?? "附件预览"} open={!!preview() && preview()?.value?.kind !== "image"} onOpenChange={open => { if (!open) closePreview(); }} footer={<>
      <If when={preview()?.value?.kind === "image"}><Button label="复制图片" onPress={() => copyPreviewImage()} /></If>
      <Button label="关闭预览" onPress={closePreview} />
    </>}>
      <If when={preview()?.busy}><Text class="text-sm text-muted-foreground">正在读取并校验附件…</Text></If>
      <If when={preview()?.error}><Text role="alert" class="text-sm text-destructive">{preview()?.error}</Text></If>
      <If when={preview()?.value?.kind === "image" && previewValid(preview()!.value!, preview()!.request.entry, preview()!.request.file)}><Image testID="chat-attachment-image" accessibilityLabel={preview()?.request.file.name ?? "附件预览"}
        src={preview()?.value?.src} style={{ width: "100%", height: 320, objectFit: "contain" }}
        onError={event => props.client.notify(`图片无法显示：${event.message}`)} /></If>
      <If when={preview()?.value?.kind === "text"}><Scroll class="max-h-96"><View selectable><Text testID="chat-attachment-text" class="text-sm font-mono text-foreground">{preview()?.value?.text}</Text></View></Scroll></If>
      <If when={preview()?.value?.truncated}><Text class="text-xs text-muted-foreground">预览已截断，原文件未修改。</Text></If>
    </Dialog>
  </View>;
}

function Composer(props: PaneProps) {
  const target = { ...props.target };
  const port = props.conversation;
  const session = () => { props.pulse(); return port.session; };
  const draft = () => session().draft(target);
  const state = () => session().sendState(target);
  const inputFocused = signal(false);
  const composing = signal(false);
  const selection = signal({ start: 0, end: 0 });
  const dismissedDraft = signal<string | null>(null);
  const highlight = signal({ draft: "", index: 0 });
  const mentions = () => {
    const config = props.client.botConfig();
    if (target.taskId || target.threadId || props.client.botId() !== target.botId || config.id !== target.botId || config.kind !== "group") return [];
    const ids = new Set(array(config.members).map(value => string(value)).filter(Boolean));
    return props.conversation.bots().filter(bot => ids.has(bot.id) && bot.id !== target.botId && bot.name.trim());
  };
  const suggestions = () => dismissedDraft() === draft().text ? [] : mentionSuggestions(draft().text, mentions());
  const commands = () => {
    if (!props.client.online() || props.client.botId() !== target.botId
      || dismissedDraft() === draft().text || !caretAtEnd()) return [];
    const config = props.client.botConfig();
    return config.id === target.botId ? slashSuggestions(config, draft().text, props.skills?.() ?? [], port.bots()) : [];
  };
  const mentionIndex = () => {
    const text = draft().text;
    const count = suggestions().length;
    return count && highlight().draft === text ? Math.min(highlight().index, count - 1) : 0;
  };
  const commandIndex = () => {
    const text = draft().text;
    const count = commands().length;
    return count && highlight().draft === text ? Math.min(highlight().index, count - 1) : 0;
  };
  const caretAtEnd = () => selection().start === draft().text.length && selection().end === draft().text.length;
  const mentionCaptureKeys = () => {
    if (!inputFocused() || composing() || !suggestions().length) return [];
    const keys: string[] = [];
    if (caretAtEnd()) {
      keys.push("arrowup", "arrowdown");
      if (returnMentions(draft().text)) keys.push("enter");
    }
    return keys;
  };
  const composerCaptureKeys = () => {
    const keys = new Set(mentionCaptureKeys());
    const items = commands();
    if (inputFocused() && !composing() && items.length && caretAtEnd()) {
      keys.add("arrowup");
      keys.add("arrowdown");
      if (slashCommandReturnPicks(items[commandIndex()]!, draft().text)) keys.add("enter");
    }
    return [...keys];
  };
  const chooseMention = (member: { id: string; name: string }) => {
    if (!sameTarget(port.target(), target) || !suggestions().some(candidate => candidate.id === member.id)) return;
    run(props.client, () => session().editCurrent(port, target, { text: withMention(draft().text, member) }));
    input?.focus();
  };
  const chooseCommand = (command: { name: string; skillId?: string }) => {
    const config = props.client.botConfig();
    const current = slashSuggestions(config, draft().text, props.skills?.() ?? [], port.bots());
    const value = current.find(item => item.name === command.name && item.skillId === command.skillId);
    if (!sameTarget(port.target(), target) || !props.client.online() || props.client.botId() !== target.botId
      || !caretAtEnd() || dismissedDraft() === draft().text || config.id !== target.botId || !value) return;
    const text = withSlashCommand(draft().text, value);
    if (text !== null) run(props.client, () => session().editCurrent(port, target, { text }));
    input?.focus();
  };
  const onMentionKeyDown = (event: { key: string; modifiers: { shift: boolean; alt: boolean; control: boolean; platform: boolean } }) => {
    const text = draft().text;
    const commandItems = commands();
    if (commandItems.length) {
      const action = mentionMenuAction(event.key, event.modifiers, { focused: inputFocused(), composing: composing(), caretAtEnd: caretAtEnd(), visible: true,
        returnPicks: slashCommandReturnPicks(commandItems[commandIndex()]!, text) });
      if (action === "up" || action === "down") {
        const index = commandIndex();
        highlight.set({ draft: text, index: (index + (action === "down" ? 1 : commandItems.length - 1)) % commandItems.length });
      } else if (action === "pick") chooseCommand(commandItems[commandIndex()]!);
      else if (action === "dismiss") dismissedDraft.set(text);
      if (action) return;
    }
    const items = suggestions();
    const action = mentionMenuAction(event.key, event.modifiers, { focused: inputFocused(), composing: composing(), caretAtEnd: caretAtEnd(), visible: items.length > 0, returnPicks: returnMentions(text) });
    if (action === "up" || action === "down") {
      const index = mentionIndex();
      highlight.set({ draft: text, index: (index + (action === "down" ? 1 : items.length - 1)) % items.length });
    } else if (action === "pick") chooseMention(items[mentionIndex()]!);
    else if (action === "dismiss") dismissedDraft.set(text);
  };
  const avatarColor = (member: { avatarColor?: string }) => BOT_AVATAR_COLORS.find(color => color.value === member.avatarColor)?.hex ?? "#777777";
  const avatarRadius = (member: { avatarShape?: string }) => member.avatarShape === "tablet" ? 7
    : member.avatarShape === "squircle" ? 8 : member.avatarShape === "wedge" ? 5 : member.avatarShape === "hex" ? 4 : 12;
  effect(() => {
    const active = inputFocused() && !composing() && (suggestions().length > 0 || commands().length > 0);
    if (!active) return;
    const unbindEscape = keymap.bind("escape", () => {
      if (inputFocused() && !composing() && (suggestions().length || commands().length)) dismissedDraft.set(draft().text);
    }, { when: "always", overFocused: true });
    const unbindTab = caretAtEnd() ? keymap.bind("tab", () => {
      const commandItems = commands();
      if (inputFocused() && !composing() && caretAtEnd() && commandItems.length) { chooseCommand(commandItems[commandIndex()]!); return; }
      const items = suggestions();
      if (inputFocused() && !composing() && caretAtEnd() && items.length) chooseMention(items[mentionIndex()]!);
    }, { when: "always", overFocused: true }) : undefined;
    return () => { unbindEscape(); unbindTab?.(); };
  });
  const height = signal(40);
  const picking = signal(false);
  const readingFiles = signal(false);
  let input: InputRef | undefined;
  let alive = true;
  cleanup(() => { alive = false; });
  const chooseFiles = async () => {
    if (picking() || readingFiles() || !session().canAttach(port, target, props.client.online())) return;
    const version = draft().version;
    const remaining = MAX_FILES - draft().files.length;
    if (remaining <= 0) { props.client.notify("每条消息最多 8 个附件。"); return; }
    picking.set(true);
    try {
      const picked = await Picker.pickFiles({ multiple: true, limit: remaining, maxSize: MAX_FILE_BYTES });
      if (!alive || !sameTarget(port.target(), target) || draft().version !== version) return;
      const tooLarge = picked.filter(item => !item.file || item.status !== "read");
      if (tooLarge.length) props.client.notify(`${tooLarge.map(item => item.name).join("、")} 超过附件大小限制，未添加。`);
      const files = picked.flatMap(item => item.status === "read" && item.file ? [item.file] : []);
      await session().attach(port, target, files, props.client.online());
    } catch (reason) { if (alive && sameTarget(port.target(), target)) props.client.notify(`未添加附件：${String(reason)}`); }
    finally { if (alive) picking.set(false); }
  };
  const attachUris = async (uris: readonly string[]) => {
    if (!uris.length || readingFiles() || picking() || !session().canAttach(port, target, props.client.online())) return;
    const version = draft().version;
    readingFiles.set(true);
    try {
      const files = await readGrantedFiles(uris, fileSystem, () => alive && props.client.online() && sameTarget(port.target(), target) && draft().version === version,
        MAX_FILES - draft().files.length);
      if (alive && sameTarget(port.target(), target) && draft().version === version) await session().attach(port, target, files, props.client.online());
    } catch (reason) { if (alive && sameTarget(port.target(), target)) props.client.notify(`未添加系统交付文件：${String(reason)}`); }
    finally { if (alive) readingFiles.set(false); }
  };
  const send = () => { void session().send(port, target, props.client.online()); };
  const submit = () => {
    const commandItems = commands();
    const command = commandItems[commandIndex()];
    if (command && mentionMenuAction("Enter", { shift: false, alt: false, control: false, platform: false }, {
      focused: inputFocused(), composing: composing(), caretAtEnd: caretAtEnd(), visible: true, returnPicks: slashCommandReturnPicks(command, draft().text),
    }) === "pick") { chooseCommand(command); return; }
    const choices = suggestions();
    const action = mentionMenuAction("Enter", { shift: false, alt: false, control: false, platform: false }, {
      focused: inputFocused(), composing: composing(), caretAtEnd: caretAtEnd(), visible: choices.length > 0, returnPicks: returnMentions(draft().text),
    });
    if (action === "pick") chooseMention(choices[mentionIndex()]!);
    else send();
  };
  const stop = () => { void session().stop(port, target, props.client.online()); };
  const accessoryContext = createComposerAccessory(port, target, {
    session,
    active: () => alive,
    busy: () => picking() || readingFiles(),
    report: reason => props.client.notify(String(reason)),
  });
  return <View testID="chat-composer" class="gap-2 border-t border-border bg-background px-4 py-3" onFileDrop={event => {
    const files = event.files.flatMap(item => item.status === "read" && item.file ? [item.file] : []);
    if (event.files.some(item => item.status === "tooLarge")) props.client.notify("部分拖入文件超过系统读取限制，未添加。");
    if (files.length) void session().attach(port, target, files, props.client.online()).catch(reason => props.client.notify(String(reason)));
    else if (!event.files.length) void attachUris(event.uris);
  }}>
    <If when={port.activity().talk === false}><Text testID="chat-readonly" class="text-sm text-muted-foreground">{port.activity().readOnlyReason ?? "此工作线程只读，当前 Host 不允许回复。草稿与附件已保留。"}</Text></If>
    <If when={port.activity().talkFiles === false && port.activity().talk !== false}>
      <Text testID="chat-attachment-unavailable" role="summary" class="text-sm text-muted-foreground">
        {draft().files.length > 0 ? "当前会话没有附件发送能力证据；已保留附件，请移除附件后发送文字。" : "当前会话没有附件发送能力证据；添加附件不可用，可继续发送文字。"}
      </Text>
    </If>
    <If when={draft().reply}>
      <View class="flex-row items-center gap-2 rounded-md border-l-2 border-primary bg-muted px-3 py-2">
        <Icon name="reply" />
        <Text class="min-w-0 flex-1 text-sm text-muted-foreground">{draft().reply?.text}</Text>
        <Button label="取消引用" variant="ghost" testID="chat-cancel-reply" onPress={() => run(props.client, () => session().editCurrent(port, target, { reply: null }))} />
      </View>
    </If>
    <If when={draft().reply && (target.taskId || target.threadId)}><Text testID="chat-thread-quote-unavailable" role="summary" class="text-sm text-muted-foreground">工作线程不支持引用回复；引用与正文已保留，请取消引用后发送。</Text></If>
    <If when={session().failedDraft(target)}>{failed => <View testID="chat-failed-draft" class="gap-2 rounded-md border border-border bg-muted px-3 py-2">
      <Text role="summary" class="text-sm text-foreground">原消息未发送成功。原提交内容仅保留在本次应用会话，请在关闭应用前处理。</Text>
      <If when={failed().text}><View selectable><Text class="line-clamp-3 text-sm text-foreground">{failed().text}</Text></View></If>
      <If when={failed().reply}><Text class="line-clamp-2 text-xs text-muted-foreground">原引用：{failed().reply?.text}</Text></If>
      <If when={failed().files.length}><Text class="text-xs text-muted-foreground">原附件：{failed().files.map(file => file.name).join("、")}；恢复后需重新添加。</Text></If>
      <Text class="text-xs text-muted-foreground">请先处理当前输入，再清空输入框恢复原稿；或明确放弃原失败草稿后继续发送当前输入。</Text>
      <View class="flex-row flex-wrap gap-2">
        <Button label="恢复未发送草稿" testID="chat-restore-failed" disabled={!session().canRestoreFailedDraft(port, target)} onPress={() => session().restoreFailedDraft(port, target)} />
        <Button label="放弃原失败草稿" testID="chat-discard-failed" variant="ghost" onPress={() => session().discardFailedDraft(port, target)} />
      </View>
    </View>}</If>
    <Each of={draft().files} key={file => file.id}>{file => <View class="flex-row items-center gap-2 rounded-md bg-muted px-2 py-1">
      <Icon name="attach" /><Text class="min-w-0 flex-1 text-xs text-foreground">{file().name} · {formatSize(file().size)}</Text>
      <Button label={`移除附件 ${file().name}`} variant="ghost" onPress={() => run(props.client, () => session().editCurrent(port, target, { files: draft().files.filter(item => item.id !== file().id) }))} />
    </View>}</Each>
    <If when={commands().length}><View testID="chat-slash-suggestions" class="flex-row flex-wrap gap-2">
      <Each of={commands()}>{(command, index) => <Button testID={`chat-slash-option-${index()}`} label={`/${command().name}`} selected={commandIndex() === index()} variant="secondary"
        onMouseEnter={() => highlight.set({ draft: draft().text, index: index() })} onPress={() => chooseCommand(command())}>
        <View class="min-w-0 flex-1 items-start"><Text class="text-sm text-foreground">/{command().name}</Text>
          <If when={command().description || command().hint}><Text class="text-xs text-muted-foreground">{command().description || command().hint || ""}</Text></If>
        </View>
      </Button>}</Each>
    </View></If>
    <If when={suggestions().length}><View testID="chat-mention-suggestions" class="flex-row flex-wrap gap-2">
      <Each of={suggestions()}>{(member, index) => <Button testID={`chat-mention-option-${index()}`} label={`@${member().name}`} selected={mentionIndex() === index()} variant="secondary"
        onMouseEnter={() => highlight.set({ draft: draft().text, index: index() })} onPress={() => chooseMention(member())}>
        <View style={{ width: 24, height: 24, borderRadius: avatarRadius(member()), backgroundColor: avatarColor(member()) }} class="items-center justify-center">
          <Text class="text-xs font-semibold text-white">{member().name.slice(0, 1).toUpperCase()}</Text>
        </View>
        <View class="min-w-0 flex-1 items-start"><Text class="text-sm text-foreground">{member().name}</Text>
          <If when={member().description}><Text class="text-xs text-muted-foreground">{member().description}</Text></If>
        </View>
      </Button>}</Each>
    </View></If>
    <Input ref={input} testID="chat-input" accessibilityLabel={target.threadId ? "线程消息" : "聊天消息输入"} value={draft().text}
      captureKeys={composerCaptureKeys()} onFocus={() => inputFocused.set(true)} onBlur={() => inputFocused.set(false)}
      onCompositionChange={event => composing.set(event.composing)} onSelectionChange={event => selection.set({ start: event.start, end: event.end })}
      onKeyDown={onMentionKeyDown}
      onChange={({ value }) => { if (dismissedDraft() !== null && dismissedDraft() !== value) dismissedDraft.set(null); run(props.client, () => session().editCurrent(port, target, { text: value })); }} multiline readonly={port.activity().talk === false}
      submitBehavior="submit" returnKeyType="send" onSubmit={submit} placeholder={target.threadId ? "回复此工作线程…" : "输入消息…"} autoCorrect={false}
      onContentSizeChange={({ size }) => height.set(Math.max(40, Math.min(160, size.height)))} style={{ height: height() + 16 }}
      pasteMaxSize={MAX_FILE_BYTES} pasteBehavior="report" onPaste={event => {
        if (!sameTarget(port.target(), target) || port.activity().talk === false) return;
        if (event.tooLarge.length) props.client.notify("部分粘贴附件超过 20 MiB，未添加。");
        if (event.files.length) void session().attach(port, target, event.files, props.client.online()).catch(reason => props.client.notify(String(reason)));
        else if (event.uris.length) void attachUris(event.uris);
        else if (!event.tooLarge.length) input?.insertText(event.text);
      }}
      class="min-w-0 rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring" />
    <View class="flex-row flex-wrap items-center justify-between gap-2">
      <Button label={session().staging(target) || readingFiles() ? "暂存附件中…" : "添加附件"} variant="ghost" busy={picking() || readingFiles() || session().staging(target)}
        disabled={picking() || readingFiles() || !session().canAttach(port, target, props.client.online())} onPress={() => { void chooseFiles(); }} testID="chat-attach"><Icon name="attach" /></Button>
      <If when={props.composerAccessory}>{accessory => <View class="flex-row items-center gap-2">{accessory()(accessoryContext)}</View>}</If>
      <View class="flex-row flex-wrap items-center gap-2">
        <If when={state().unknown}><Button label="核对原发送请求" busy={state().reviewing} disabled={!props.client.online() || !state().canReview}
          onPress={() => { void session().reviewSend(port, target); }} testID="chat-review-send" /></If>
        <If when={port.activity().canStop}>
          <Button label="停止" variant="secondary" busy={session().stopState(target)?.pending}
            disabled={!props.client.online() || session().actionBlocked(`stop:${laneKey(target)}`)}
            onPress={stop} testID="chat-stop"><Icon name="stop" /></Button>
        </If>
        <If when={session().stopState(target)?.unknown}><Button label="核对原停止请求" busy={session().stopState(target)?.pending}
          disabled={!session().canReviewStop(port, target, props.client.online())} onPress={() => { void session().reviewStop(port, target, props.client.online()); }} testID="chat-review-stop" /></If>
        <Button label={state().pending ? "正在发送…" : "发送"} variant="primary" busy={state().pending}
          disabled={readingFiles() || picking() || !session().canSend(port, target, props.client.online())} onPress={send} testID="chat-send"><Icon name="send" /></Button>
      </View>
    </View>
    <If when={session().notice(target)}><Text testID="chat-send-notice" role="summary" class="text-xs text-muted-foreground">{session().notice(target)}</Text></If>
    <If when={session().stopState(target)?.notice}><Text role="summary" class="text-xs text-muted-foreground">{session().stopState(target)?.notice}</Text></If>
    <If when={port.activity().working}><Text class="text-xs text-muted-foreground">Bot 正在工作；消息的接收或排队状态由 Host 确认。</Text></If>
    <Text class="text-xs text-muted-foreground">回车发送，Shift+回车换行。发送中仍可编辑下一版草稿。</Text>
  </View>;
}

function MessageRow(props: RowProps) {
  const session = () => { props.pulse(); return props.conversation.session; };
  const wanted = () => entryTarget(props.entry);
  const state = () => session().reactionState(wanted());
  const allowedReaction = () => session().canReact(props.conversation, props.target, wanted(), props.client.online());
  const actionState = () => session().actionState(entryKey(wanted()));
  const hostBrief = () => !!props.target.threadId && props.entry.botId === props.target.threadId
    && props.entry.kind === "user" && props.entry.data.from === "host";
  const transfer = () => props.entry.kind === "notice" ? transferNotice(props.entry.data) : null;
  const initialBrief = () => hostBrief() && props.entry.id === props.toldEntryId();
  const doAction = (kind: EntryAction["kind"], value?: string) => {
    const entry = wanted();
    const action: EntryAction = kind === "permission" ? { kind, entry, optionId: value ?? "" } : kind === "decision" ? { kind, entry, choice: value ?? "" } : { kind, entry };
    void session().entryAction(props.conversation, props.target, action, props.client.online());
  };
  const canAction = (kind: EntryAction["kind"], value?: string) => {
    const entry = wanted();
    const action: EntryAction = kind === "permission" ? { kind, entry, optionId: value ?? "" } : kind === "decision" ? { kind, entry, choice: value ?? "" } : { kind, entry };
    return !session().entryBusy(props.target, entry) && actionAllowed(props.conversation, props.target, action, props.client.online());
  };
  const menuItems = () => {
    const target = { ...props.target };
    const entry = { ...wanted() };
    const port = props.conversation;
    const copy = async () => {
      const current = currentEntry(port, target, entry);
      if (!current || !canCopy(port, target, entry)) return;
      try {
        const result = await copyChatText(copyText(current), text => Clipboard.writeText(text));
        props.client.notify(!result.accepted ? "更新的复制操作已覆盖此请求。" : result.result === "written" ? "已复制消息。" : result.result === "requested" ? "已请求复制；系统尚未确认写入。" : "系统未写入剪贴板。");
      } catch (reason) { props.client.notify(`复制未完成：${String(reason)}`); }
    };
    return [
      { label: "复制消息", disabled: !canCopy(port, target, entry), onSelect: () => { void copy(); } },
      { label: "引用回复", disabled: !session().canQuote(port, target, entry), onSelect: () => run(props.client, () => session().quote(port, target, entry)) },
      { label: "从此消息创建工作线程…", disabled: !!target.threadId || !port.createThreadFromEntry || !replyable(currentEntry(port, target, entry)) || !props.client.online(), onSelect: () => props.onNewThread(entry) },
      ...QUICK_REACTIONS.map(emoji => ({ label: `反应 ${emoji}`, disabled: !session().canReact(port, target, entry, props.client.online()), onSelect: () => { void session().react(port, target, entry, emoji, props.client.online()); } })),
    ];
  };
  return <View testID={`chat-entry:${entryKey(wanted())}`} class={`min-w-0 gap-2 rounded-lg border ${props.findActive ? "border-primary" : "border-border"} p-3 ${props.entry.kind === "user" ? "bg-secondary" : "bg-card"}`}>
    <View class="flex-row items-center justify-between gap-2">
      <Text class="min-w-0 flex-1 text-xs font-medium text-muted-foreground">{hostBrief() ? "线程任务说明" : messageLabel(props.entry)}</Text>
      <If when={statusLabel(props.entry)}><Badge text={statusLabel(props.entry)} /></If>
      <If when={!hostBrief()}><Menu label={`消息操作 ${props.entry.id}`} icon="more" items={menuItems()} /></If>
    </View>
    <If when={object(props.entry.data.thread).title}><Text class="text-xs text-muted-foreground">工作 · {string(object(props.entry.data.thread).title)}</Text></If>
    <If when={object(props.entry.data.replyTo).id}><Button label={`引用：${string(object(props.entry.data.replyTo).text)}`} variant="ghost"
      onPress={() => props.onQuoteJump(string(object(props.entry.data.replyTo).id))} /></If>
    <If when={initialBrief()}><ThreadBrief entryId={props.entry.id} text={string(props.entry.data.text)} /></If>
    <If when={hostBrief() && !initialBrief()}><View selectable><Text class="text-sm text-muted-foreground">{string(props.entry.data.text)}</Text></View></If>
    <If when={!hostBrief()}><If when={props.entry.kind === "permission"} else={<If when={props.entry.kind === "notice" && props.entry.data.decision === true} else={
      <If when={props.entry.kind === "user"} else={<If when={transfer()} else={<Markdown text={props.entry.text || string(props.entry.data.output)} />}>
        {notice => <TransferNoticeView entryId={props.entry.id} notice={notice()} />}
      </If>}><View selectable><Text class="text-sm text-foreground">{props.entry.text}</Text></View></If>
    }>
      <Card title={string(props.entry.data.question, props.entry.text)}>
        <If when={props.entry.data.status === "pending"} else={<Text class="text-sm text-muted-foreground">{string(props.entry.data.selected, statusLabel(props.entry) || "此选择已结束。")}</Text>}>
          <Each of={decisionChoices(props.entry)}>{(choice, index) => <Button label={`${index() + 1}. ${choice()}${props.entry.data.recommended === index() ? " · 建议" : ""}`}
            disabled={!canAction("decision", choice())} busy={actionState()?.pending} onPress={() => doAction("decision", choice())} />}</Each>
          <Each of={ownAnswerAllowed(props.conversation, props.target, wanted()) ? [wanted()] : []} key={entry => entryKey(entry)}>
            {entry => <OwnAnswer client={props.client} conversation={props.conversation} target={props.target} pulse={props.pulse} entry={entry()} />}
          </Each>
        </If>
      </Card>
    </If>}>
      <Card title={string(props.entry.data.title, "需要批准的操作")}>
        <If when={props.entry.data.cwd}><Text class="text-xs text-muted-foreground">工作目录：{string(props.entry.data.cwd)}</Text></If>
        <View selectable><Text class="text-sm font-mono text-foreground">{string(props.entry.data.command) || string(props.entry.data.detail, props.entry.data.detail ? JSON.stringify(props.entry.data.detail, null, 2) : "")}</Text></View>
        <If when={props.entry.data.diffs}><View selectable><Text class="text-xs font-mono text-foreground">{JSON.stringify(props.entry.data.diffs, null, 2)}</Text></View></If>
        <If when={props.entry.data.status === "pending"} else={<Text class="text-sm text-muted-foreground">{statusLabel(props.entry)}</Text>}>
          <Each of={permissionOptions(props.entry)} key={option => option.id}>{option => <Button label={option().label} disabled={!canAction("permission", option().id)}
            busy={actionState()?.pending} onPress={() => doAction("permission", option().id)} />}</Each>
          <If when={permissionOptions(props.entry).length === 0}><Text class="text-sm text-muted-foreground">Host 未提供可用批准选项，未代拟选项。</Text></If>
        </If>
      </Card>
    </If></If>
    <Each of={entryFiles(props.entry)} key={file => fileKey(file)}>{file => <AttachmentRow client={props.client} conversation={props.conversation} target={props.target} pulse={props.pulse}
      preview={props.preview} onClosePreview={props.onClosePreview} onCopyImage={props.onCopyImage} entry={wanted()} file={file()} onPreview={props.onPreview} />}</Each>
    <If when={props.entry.kind === "agent" && props.entry.data.final === true && object(props.entry.data.artifact).id}>
      <Card title={string(object(props.entry.data.artifact).title, "产物")}><Button label="在 Library 查看产物" disabled={!props.client.online() || !props.conversation.openArtifact} onPress={() => {
        if (!props.conversation.openArtifact?.(props.target, wanted())) props.client.notify("当前产物卡片不可打开；可从 Library 读取当前版本。");
      }} /></Card>
    </If>
    <If when={props.queue || (props.entry.kind === "user" && props.entry.data.status === "queued")}>
      <View class="flex-row flex-wrap gap-2">
        <Button label="现在处理" testID={`chat-steer:${props.entry.id}`} disabled={!canAction("steer")} onPress={() => doAction("steer")} />
        <Button label="撤回排队消息" testID={`chat-unqueue:${props.entry.id}`} disabled={!canAction("unqueue")} onPress={() => doAction("unqueue")} />
        <If when={!props.conversation.activity().canQueueActions}><Text class="text-xs text-muted-foreground">当前 Host 未声明队列操作能力。</Text></If>
      </View>
    </If>
    <If when={actionState()?.notice}><Text role="summary" class="text-xs text-muted-foreground">{actionState()?.notice}</Text></If>
    <View class="flex-row flex-wrap gap-1"><Each of={session().reactionsFor(props.entry)} key={emoji => `${entryKey(wanted())}:${emoji}`}>
      {emoji => <Button label={emoji()} selected variant="ghost" disabled={!allowedReaction()}
        onPress={() => { void session().react(props.conversation, props.target, wanted(), emoji(), props.client.online()); }} />}
    </Each></View>
    <If when={state()?.notice}><Text role="summary" class="text-xs text-muted-foreground">{state()?.notice}</Text></If>
    <If when={state()?.unknown}>
      <View class="flex-row flex-wrap gap-2">
        <Button label="核对当前反应" busy={state()?.pending} disabled={!props.client.online() || !!state()?.pending || !replyable(currentEntry(props.conversation, props.target, wanted()))}
          onPress={() => { void session().reviewReaction(props.conversation, props.target, wanted(), props.client.online()); }} />
        <If when={state()?.review}><Button label="按当前状态继续（原操作仍未确认）" onPress={() => {
          const review = state()?.review;
          if (review) session().continueReaction(props.conversation, props.target, wanted(), review.request, props.client.online());
        }} /></If>
      </View>
    </If>
  </View>;
}

function CreateThreadFromMessage(props: { client: FeatureClient; conversation: Conversation; target: ChatTarget; entry: EntryTarget; quote: string; revision?: number; truncated: boolean; onClose: () => void }) {
  const instruction = signal("");
  const pending = signal(false);
  const error = signal("");
  const submit = async () => {
    if (pending() || !instruction().trim() || !props.conversation.createThreadFromEntry) return;
    pending.set(true); error.set("");
    try {
      const result = await props.conversation.createThreadFromEntry(props.target, props.entry, props.quote, props.revision, instruction());
      props.client.notify(result.message);
      if (result.outcome === "succeeded") props.onClose(); else error.set(result.message);
    } catch (reason) { error.set(String(reason)); }
    finally { pending.set(false); }
  };
  return <Dialog title="从消息创建工作线程" open onOpenChange={open => { if (!open && !pending()) props.onClose(); }} footer={<>
    <Button label="取消" disabled={pending()} onPress={props.onClose} />
    <Button label="创建线程" variant="primary" busy={pending()} disabled={pending() || !props.client.online() || !instruction().trim()} onPress={() => { void submit(); }} />
  </>}>
    <View class="gap-2">
      <Text class="text-sm font-medium text-foreground">引用消息</Text>
      <View class="max-h-40 rounded-md border border-border bg-muted p-3"><Scroll><Text class="text-sm text-muted-foreground">{props.quote || "（消息没有可显示的正文）"}</Text></Scroll></View>
      <Text class="text-xs text-muted-foreground">引用内容{props.truncated ? "已截取前 4000 个字符" : ""}会作为新线程任务上下文发送；不会修改原消息。</Text>
    </View>
    <Field label="线程任务指令" value={instruction()} onChange={instruction.set} multiline description="填写希望新工作线程继续完成的任务。" error={error()} testID="chat-new-thread-instruction" />
  </Dialog>;
}

function ThreadBrief(props: { entryId: string; text: string }) {
  const expanded = signal(false);
  return <View class="gap-2 rounded-md border border-border bg-muted p-3">
    <Button label={expanded() ? "收起线程最初说明" : "展开线程最初说明"} variant="ghost"
      testID={`thread-initial-brief:${props.entryId}`} onPress={() => expanded.update(value => !value)} />
    <If when={expanded()}><View selectable><Text class="text-sm text-muted-foreground">{props.text}</Text></View></If>
  </View>;
}

function TransferNoticeView(props: { entryId: string; notice: NonNullable<ReturnType<typeof transferNotice>> }) {
  const expanded = signal(false);
  const title = () => props.notice.kind === "handoff"
    ? props.notice.status === "draft" ? "上下文转交草稿" : props.notice.status === "sent" ? "上下文已转交" : "已保留当前会话"
    : props.notice.title;
  const switchNames = () => props.notice.kind === "agentSwitch" ? `${props.notice.from} → ${props.notice.to}` : "";
  const detail = () => props.notice.kind === "handoff" ? props.notice.text : props.notice.carried;
  return <View class="gap-2 rounded-md border border-border bg-muted p-3" testID={`chat-transfer:${props.entryId}`}>
    <Text class="text-sm font-medium text-foreground">{title()}</Text>
    <If when={props.notice.kind === "agentSwitch"}><Text class="text-xs text-muted-foreground">{switchNames()}</Text></If>
    <If when={detail()}><Button label={expanded() ? `收起${title()}` : `展开${title()}`} variant="ghost"
      testID={`chat-transfer-toggle:${props.entryId}`} onPress={() => expanded.update(value => !value)} /></If>
    <If when={expanded() && detail()}><View selectable><Text class="text-sm text-muted-foreground">{detail()}</Text></View></If>
  </View>;
}

function OwnAnswer(props: PaneProps & { entry: EntryTarget }) {
  const target = { ...props.target };
  const entry = { ...props.entry };
  const session = () => { props.pulse(); return props.conversation.session; };
  const disabled = () => !props.client.online() || !ownAnswerAllowed(props.conversation, target, entry)
    || session().entryBusy(target, entry) || session().sendState(target).pending || session().sendState(target).unknown || props.conversation.activity().talk === false;
  return <View class="gap-2">
    <Field label="自己的回答" value={session().answer(entry)} onChange={value => session().editAnswer(props.conversation, target, entry, value)}
      disabled={disabled()} testID={`chat-answer:${entry.id}`} placeholder="也可以用自己的话回答" />
    <Button label="发送这个回答" disabled={disabled() || !session().answer(entry).trim()}
      onPress={() => run(props.client, () => session().sendAnswer(props.conversation, target, entry, props.client.online()))} />
  </View>;
}

function AttachmentRow(props: PaneProps & { entry: EntryTarget; file: Attachment; onPreview: (request: FileRequest) => void; preview: () => PreviewState | null; onClosePreview: () => void; onCopyImage: (state: PreviewState) => void }) {
  const session = () => { props.pulse(); return props.conversation.session; };
  const key = () => saveFileKey(props.entry, props.file);
  const state = () => session().actionState(key());
  const current = () => props.client.online() && fileCurrent(props.conversation, props.target, props.entry, props.file);
  const inlineImage = () => {
    const state = props.preview();
    const value = state?.value;
    return state && value?.kind === "image" && previewValid(value, props.entry, props.file) ? value : null;
  };
  return <View class="gap-1 rounded-md border border-border bg-muted p-2">
    <View class="flex-row flex-wrap items-center gap-2"><Icon name="attach" /><Text class="min-w-0 flex-1 text-sm text-foreground">{props.file.name} · {formatSize(props.file.size)}</Text>
      <Button label={inlineImage() ? "收起图片预览" : "查看附件"} variant="ghost" testID={`chat-attachment-open:${props.file.id}`} disabled={!current()} onPress={() => {
        if (!current()) return;
        if (inlineImage()) props.onClosePreview();
        else props.onPreview({ entry: { ...props.entry }, file: { ...props.file } });
      }} />
      <If when={inlineImage()}><Button label="复制图片" variant="ghost" onPress={() => {
        const state = props.preview();
        if (state) props.onCopyImage(state);
      }} /></If>
      <If when={!!props.conversation.saveAttachment}><Button label="保存附件" variant="ghost" busy={state()?.pending}
        disabled={!current() || session().actionBlocked(key())} onPress={() => {
          const target = { ...props.target };
          const entry = { ...props.entry };
          const file = { ...props.file };
          void session().saveFile(props.conversation, target, entry, file, () => props.client.online() && fileCurrent(props.conversation, target, entry, file));
        }} /></If>
    </View>
    <If when={inlineImage()}>{value => <Image testID="chat-attachment-inline-image" accessibilityLabel={props.file.name}
      src={value().src} style={{ width: "100%", maxWidth: 480, height: 280, objectFit: "contain" }}
      onError={event => props.client.notify(`图片无法显示：${event.message}`)} />}</If>
    <If when={!props.conversation.saveAttachment}><Text class="text-xs text-muted-foreground">当前适配器未提供系统保存能力，尚未保存到本地。</Text></If>
    <If when={state()?.notice}><Text role="summary" class="text-xs text-muted-foreground">{state()?.notice}</Text></If>
    <If when={props.file.kind === "shared"}><Text class="text-xs text-muted-foreground">Agent 共享文件；读取后校验完整性。</Text></If>
  </View>;
}

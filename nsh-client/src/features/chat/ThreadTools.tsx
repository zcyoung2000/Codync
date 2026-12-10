import { cleanup, Clipboard, signal, Text } from "nsh";
import { AlertDialog } from "nsh/base";
import type { AppStore } from "../../app/store";
import { string, type JsonObject } from "../contracts";
import { createMutation } from "../requests";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Menu } from "../../ui/Menu";
import { ThreadModelEditor } from "./ThreadModelEditor";
import { copyChatText } from "./copy-image";
import { selectedThreadModel } from "./thread-model";
import { droppableWork } from "./work-actions";
import { createWorkQueue, workQueueGivers, type WorkQueueTicket } from "./work-queue";
import type { WorkQueueMethod } from "../../app/protocol";

export function CreateThread(props: { store: AppStore; botId: string; onClose: () => void }) {
  const instruction = signal("");
  const pending = signal(false);
  const error = signal("");
  const submit = async () => {
    if (pending() || !instruction().trim()) return;
    pending.set(true); error.set("");
    try {
      const receipt = await props.store.startThread(props.botId, instruction().trim());
      props.store.notify(receipt.message);
      if (receipt.outcome === "succeeded") props.onClose(); else error.set(receipt.message);
    } finally { pending.set(false); }
  };
  return <Dialog title="新建工作线程" open onOpenChange={open => { if (!open && !pending()) props.onClose(); }} footer={<>
    <Button label="取消" disabled={pending()} onPress={props.onClose} /><Button label="创建线程" variant="primary" disabled={pending() || !props.store.online() || props.store.botId() !== props.botId || !instruction().trim()} busy={pending()} onPress={() => void submit()} />
  </>}>
    <Field label="任务指令" value={instruction()} onChange={instruction.set} multiline description="由当前 Bot 创建独立工作线程。" />
    <If when={error()}><Text role="alert" class="text-sm text-destructive">{error()}</Text></If>
  </Dialog>;
}

export function ThreadActions(props: { store: AppStore; botId: string; task: JsonObject }) {
  const editing = signal(false);
  const modelEditing = signal(false);
  const title = signal("");
  const mutation = createMutation(props.store.feature);
  const queue = createWorkQueue(props.store);
  cleanup(queue.close);
  const cuttingIn = signal<WorkQueueTicket | null>(null);
  const queueCan = (method: WorkQueueMethod) => !mutation.blocked() && queue.can(method, props.botId, string(props.task.id));
  const queueRun = (method: WorkQueueMethod, label: string) => {
    const ticket = queue.capture(method, props.botId, string(props.task.id));
    if (ticket) void queue.run(method, ticket, label);
  };
  const stopWork = async () => {
    const ticket = queue.capture("stopWork", props.botId, string(props.task.id));
    if (!ticket) return;
    const answer = await AlertDialog.show({ title: "停止此工作？", description: "此前已经产生的更改会保留。", actions: [
      { id: "cancel", label: "取消", role: "cancel" }, { id: "stop", label: "停止工作", role: "destructive" },
    ] });
    if (answer.action === "stop") await queue.run("stopWork", ticket, "停止工作");
  };
  const givers = () => {
    const ticket = cuttingIn();
    const context = ticket && queue.current(ticket) ? queue.context(ticket.botId, ticket.taskId) : null;
    return context ? workQueueGivers(context) : [];
  };
  const current = () => props.store.botId() === props.botId;
  const canDrop = () => current() && props.store.online() && !mutation.blocked()
    && droppableWork(props.store.snapshot(), props.botId, string(props.task.id)) !== null;
  const openChat = () => {
    props.store.page.set("bots");
    void props.store.select(props.botId);
  };
  const copyTitle = async () => {
    const text = props.task.title;
    if (typeof text !== "string") return;
    try {
      const outcome = await copyChatText(text, value => Clipboard.writeText(value));
      props.store.notify(!outcome.accepted ? "更新的复制操作已覆盖此请求。" : outcome.result === "written" ? "已复制线程标题。" : outcome.result === "requested" ? "已请求复制线程标题；系统尚未确认写入。" : "系统未写入剪贴板。");
    } catch (reason) { props.store.notify(`复制线程标题未完成：${String(reason)}`); }
  };
  const remove = async () => {
    const id = string(props.task.id);
    const owner = props.botId;
    props.store.tick();
    if (!canDrop()) return;
    const answer = await AlertDialog.show({ title: `删除工作“${string(props.task.title)}”？`, description: "删除工作及其线程记录。", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "delete", label: "删除工作", role: "destructive" }] });
    if (answer.action === "delete") {
      props.store.tick();
      if (current() && props.store.online() && string(props.task.id) === id
        && droppableWork(props.store.snapshot(), owner, id) !== null) {
        await mutation.run("dropWork", { botId: owner, taskId: id }, "删除工作");
      }
    }
  };
  return <>
    <Menu label={`工作操作 ${string(props.task.title)}`} icon="more" items={[
      { label: "重命名…", disabled: !current() || mutation.blocked(), onSelect: () => { title.set(string(props.task.title)); editing.set(true); } },
      { label: "打开线程", disabled: !current() || !props.store.online() || !!props.store.threadOpenState()?.pending || !string(props.task.thread), onSelect: () => {
        void props.store.openThread({ botId: props.botId, taskId: string(props.task.id), threadId: string(props.task.thread) });
      } },
      { label: "打开 Bot 聊天", disabled: !!props.store.selectionAction() || !!props.store.threadOpenState()?.pending, onSelect: openChat },
      { label: "线程模型与选项…", disabled: !selectedThreadModel(props.store, props.botId, string(props.task.id)), onSelect: () => modelEditing.set(true) },
      { label: "复制标题", disabled: typeof props.task.title !== "string", onSelect: () => { void copyTitle(); } },
      { label: "停止工作…", disabled: !queueCan("stopWork"), onSelect: () => { void stopWork(); } },
      { label: "排到最前", disabled: !queueCan("workFirst"), onSelect: () => queueRun("workFirst", "排到最前") },
      { label: "仍然开始", disabled: !queueCan("workStartAnyway"), onSelect: () => queueRun("workStartAnyway", "仍然开始") },
      { label: "插队…", disabled: !queueCan("workCutIn"), onSelect: () => cuttingIn.set(queue.capture("workCutIn", props.botId, string(props.task.id))) },
      { label: "再试一次", disabled: !queueCan("retryWork"), onSelect: () => queueRun("retryWork", "重新排队") },
      { label: "删除工作…", disabled: !canDrop(), onSelect: () => void remove() },
    ]} />
    <Dialog title="选择让位的工作" open={cuttingIn() !== null} onOpenChange={open => { if (!open) cuttingIn.set(null); }} footer={<Button label="取消" onPress={() => cuttingIn.set(null)} />}>
      <Text class="text-sm text-muted-foreground">所有席位已占用。选择让位的工作：它的线程将关闭，任务稍后重新开始。最终安排以 Host 状态为准。</Text>
      <Each of={givers()}>{giver => <Button label={string(giver().title, "未命名工作")} disabled={!cuttingIn() || !queue.current(cuttingIn()!) || !queue.can("workCutIn", cuttingIn()!.botId, cuttingIn()!.taskId, string(giver().id))} onPress={() => {
        const ticket = cuttingIn();
        if (ticket) { cuttingIn.set(null); void queue.run("workCutIn", ticket, "插队", string(giver().id)); }
      }} />}</Each>
      <If when={givers().length === 0}><Text role="summary" class="text-sm text-muted-foreground">原目标已变化或没有可让位的工作，请关闭后重新选择。</Text></If>
    </Dialog>
    <If when={queue.notice()}><Text role="summary" class="text-xs text-muted-foreground">{queue.notice()}</Text></If>
    <Dialog title="重命名工作" open={editing()} onOpenChange={editing.set} footer={<><Button label="取消" onPress={() => editing.set(false)} /><Button label="保存名称" disabled={!current() || mutation.blocked() || !title().trim()} onPress={() => {
      void mutation.run("renameWork", { botId: props.botId, taskId: props.task.id ?? null, title: title().trim() }, "重命名工作").then(result => { if (result?.outcome === "succeeded") editing.set(false); });
    }} /></>}><Field label="工作名称" value={title()} onChange={title.set} /><If when={mutation.error()}><Text role="alert" class="text-sm text-destructive">{mutation.error()}</Text></If></Dialog>
    <If when={modelEditing()}><ThreadModelEditor store={props.store} botId={props.botId} taskId={string(props.task.id)} onClose={() => modelEditing.set(false)} /></If>
  </>;
}

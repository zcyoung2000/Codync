import { Clipboard, signal, Text } from "nsh";
import { AlertDialog } from "nsh/base";
import type { AppStore } from "../../app/store";
import { string, type JsonObject } from "../contracts";
import { createMutation } from "../requests";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Menu } from "../../ui/Menu";
import { ThreadModelEditor } from "./ThreadModelEditor";
import { selectedThreadModel } from "./thread-model";
import { droppableWork } from "./work-actions";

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
      const result = await Clipboard.writeText(text);
      props.store.notify(result === "written" ? "已复制线程标题。" : result === "requested" ? "已请求复制线程标题；系统尚未确认写入。" : "系统未写入剪贴板。");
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
      { label: "删除工作…", disabled: !canDrop(), onSelect: () => void remove() },
    ]} />
    <Dialog title="重命名工作" open={editing()} onOpenChange={editing.set} footer={<><Button label="取消" onPress={() => editing.set(false)} /><Button label="保存名称" disabled={!current() || mutation.blocked() || !title().trim()} onPress={() => {
      void mutation.run("renameWork", { botId: props.botId, taskId: props.task.id ?? null, title: title().trim() }, "重命名工作").then(result => { if (result?.outcome === "succeeded") editing.set(false); });
    }} /></>}><Field label="工作名称" value={title()} onChange={title.set} /><If when={mutation.error()}><Text role="alert" class="text-sm text-destructive">{mutation.error()}</Text></If></Dialog>
    <If when={modelEditing()}><ThreadModelEditor store={props.store} botId={props.botId} taskId={string(props.task.id)} onClose={() => modelEditing.set(false)} /></If>
  </>;
}

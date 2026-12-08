import { cleanup, effect, signal, Text, untracked, View } from "nsh";
import { Speech } from "nsh-extra";
import type { ComposerAccessoryContext, DraftInsertion } from "../chat/contracts";
import { Button } from "../../ui/Button";
import type { Recognition } from "./dictation";

const retainedTranscripts = new Map<string, string>();

export function ComposerDictation(props: { context: ComposerAccessoryContext }) {
  const lane = JSON.stringify([props.context.target.botId, props.context.target.taskId ?? null, props.context.target.threadId ?? null]);
  const available = signal(false);
  const active = signal(false);
  const notice = signal("");
  const retained = signal(retainedTranscripts.get(lane) ?? "");
  let alive = true;
  let generation = 0;
  let recognition: Recognition | null = null;
  let ticket: DraftInsertion | null = null;
  let unsubscribe: (() => void)[] = [];
  let transcript = "";
  const retain = (text: string) => {
    if (text) retainedTranscripts.set(lane, text);
    else retainedTranscripts.delete(lane);
    retained.set(text);
  };
  const clear = () => {
    for (const stop of unsubscribe) stop();
    unsubscribe = []; recognition = null; ticket = null; active.set(false);
  };
  const abort = () => {
    generation++;
    const previous = recognition;
    if (transcript) retain(transcript);
    clear(); previous?.abort();
  };
  void Speech.available().then(value => { if (alive) available.set(value); }).catch(() => { if (alive) notice.set("无法查询系统听写能力。"); });
  effect(() => {
    const current = props.context.capture();
    const disabled = props.context.disabled();
    untracked(() => {
      if (recognition && ticket && (disabled || !current || JSON.stringify(current) !== JSON.stringify(ticket))) {
        abort(); notice.set("草稿或聊天目标已变化，已停止听写；识别结果保留待检查。");
      }
    });
  });
  const start = () => {
    if (!alive || active() || retained() || props.context.disabled()) return;
    if (retainedTranscripts.size >= 16 && !retainedTranscripts.has(lane)) { notice.set("请先处理其他聊天中保留的听写文本。"); return; }
    ticket = props.context.capture();
    if (!ticket) return;
    const captured = ticket;
    const request = ++generation;
    transcript = "";
    active.set(true); notice.set("正在启动听写…");
    try {
      recognition = Speech.start({ interim: true });
      unsubscribe = [
        recognition.on("start", () => { if (alive && generation === request) notice.set("正在听写，结束后加入草稿。"); }),
        recognition.on("result", value => { if (alive && generation === request) transcript = value.text; }),
        recognition.on("end", value => {
          if (!alive || generation !== request) return;
          const text = value.text || transcript;
          clear();
          if (value.error || !props.context.append(captured, text)) {
            retain(text); notice.set(value.error ? "听写中断，识别结果保留待检查。" : "草稿已变化，识别结果未自动写入。");
          } else { retain(""); notice.set("听写已加入草稿，尚未发送。"); }
          transcript = "";
        }),
      ];
    } catch (error) { clear(); notice.set(String(error)); }
  };
  cleanup(() => { alive = false; abort(); });
  return <View class="gap-1">
    <If when={available()}><Button label={active() ? "结束听写" : "听写"} variant="ghost" disabled={props.context.disabled() || !!retained()} onPress={() => { if (active()) recognition?.stop(); else start(); }} /></If>
    <If when={retained()}><Text style={{ userSelect: "text" }} class="max-h-24 text-sm text-foreground">{retained()}</Text><View class="flex-row gap-2">
      <Button label="加入当前草稿" disabled={props.context.disabled()} onPress={() => { const current = props.context.capture(); if (current && props.context.append(current, retained())) { retain(""); notice.set("已加入当前草稿，尚未发送。"); } }} />
      <Button label="丢弃听写" variant="ghost" onPress={() => retain("")} />
    </View></If>
    <If when={notice()}><Text role="summary" class="text-xs text-muted-foreground">{notice()}</Text></If>
  </View>;
}

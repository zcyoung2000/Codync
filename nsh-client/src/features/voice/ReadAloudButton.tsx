import { cleanup, effect, signal, untracked, View } from "nsh";
import { SpeechOutput } from "codync-system";
import type { AppStore } from "../../app/store";
import { array, number, object, string } from "../contracts";
import { Button } from "../../ui/Button";

export function ReadAloudButton(props: { store: AppStore }) {
  const output = new SpeechOutput();
  const active = signal(false);
  let timer: ReturnType<typeof setInterval> | undefined;
  let request = "";
  let captured = "";
  const reply = () => {
    const thread = object(props.store.snapshot().selectedThread);
    return array(props.store.snapshot()[thread.threadId ? "threadMessages" : "messages"]).map(object)
      .filter(row => row.kind === "agent" && object(row.data).final === true && object(row.data).removed !== true)
      .sort((left, right) => number(right.seq) - number(left.seq))[0];
  };
  const identity = () => JSON.stringify([props.store.identity(), reply()?.id, reply()?.seq, reply()?.text]);
  const stop = () => { output.stop(); active.set(false); if (timer) { clearInterval(timer); timer = undefined; } };
  effect(() => { const current = identity(); untracked(() => { if (active() && current !== captured) stop(); }); });
  cleanup(() => { if (timer) clearInterval(timer); output.close(); output.dispose(); });
  return <View><Button label={active() ? "停止朗读" : "朗读回复"} variant="ghost" disabled={!active() && !string(reply()?.text)} onPress={() => {
    if (active()) { stop(); return; }
    const text = string(reply()?.text);
    if (!text) return;
    if (new TextEncoder().encode(text).length > 16 * 1024) { props.store.notify("回复超过朗读上限，请选择较短的内容。"); return; }
    try {
      captured = identity(); request = output.speak(text, 175); active.set(true);
      timer = setInterval(() => {
        const state = object(output.poll());
        if (state.id !== request || !["ended", "failed"].includes(string(state.state))) return;
        if (state.state === "failed") props.store.notify(string(state.error, "朗读失败。"));
        stop();
      }, 100);
    } catch (error) { stop(); props.store.notify(String(error)); }
  }} /></View>;
}

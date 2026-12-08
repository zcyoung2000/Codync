import { cleanup, effect, keymap, signal, Text, untracked, View, type InputRef } from "nsh";
import { Input } from "nsh/base";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import type { ChatEntry } from "./contracts";
import { ConversationFind, type FindMatch } from "./find";

export function FindBar(props: { entries(): readonly ChatEntry[]; focusKey: number; onMatch: (match: FindMatch | null, scroll: boolean) => void; onClose: () => void }) {
  const query = signal("");
  const revision = signal(0);
  const finder = new ConversationFind();
  let input: InputRef | undefined;
  let previousQuery = "";
  let composing = false;
  let active = true;
  const current = () => { revision(); return finder.current(); };
  const limited = () => { revision(); return finder.truncated; };
  const step = (forward: boolean) => { const match = finder.step(forward); revision.update(value => value + 1); props.onMatch(match, true); };
  keymap.bind("mod+g", () => step(true));
  keymap.bind("mod+shift+g", () => step(false));
  effect(() => {
    const entries = props.entries();
    const text = query();
    untracked(() => {
      finder.update(entries, text);
      revision.update(value => value + 1);
      props.onMatch(finder.current(), text !== previousQuery);
      previousQuery = text;
    });
  });
  effect(() => {
    props.focusKey;
    const timer = setTimeout(() => { if (active) { input?.focus(); input?.setSelection(0, query().length); } }, 0);
    cleanup(() => clearTimeout(timer));
  });
  cleanup(() => { active = false; props.onMatch(null, false); });
  return <View testID="chat-find-bar" role="search" class="gap-2 border-b border-border bg-muted px-4 py-3">
    <View class="flex-row flex-wrap items-center gap-2">
      <View class="min-w-40 flex-1"><Input ref={input} testID="chat-find-input" accessibilityLabel="查找当前会话" value={query()} maxLength={256} autoFocus selectTextOnFocus
        placeholder="查找已载入的消息正文" autoCorrect={false} captureKeys={["enter", "shift+enter"]}
        onChange={({ value }) => query.set(value)} onCompositionChange={event => { composing = event.composing; }}
        onKeyDown={event => { if (!composing && event.key === "Enter") step(!event.modifiers.shift); }}
        class="min-h-8 rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground focus-visible:ring-2 focus-visible:ring-ring" /></View>
      <Text testID="chat-find-count" role="summary" class="text-xs text-muted-foreground">{!query().trim() ? "已载入正文" : current() ? `${finder.active + 1} / ${finder.matches.length}${finder.truncated ? "+" : ""}` : "无匹配结果"}</Text>
      <Button label="上一个匹配" iconOnly disabled={!current()} onPress={() => step(false)} testID="chat-find-previous"><Text class="text-foreground">↑</Text></Button>
      <Button label="下一个匹配" iconOnly disabled={!current()} onPress={() => step(true)} testID="chat-find-next"><Icon name="down" /></Button>
      <Button label="关闭会话查找" iconOnly variant="ghost" onPress={props.onClose} testID="chat-find-close"><Icon name="close" /></Button>
    </View>
    <If when={current()}>{() => <Text testID="chat-find-preview" class="line-clamp-2 text-sm text-foreground">{current()!.start > 60 ? "…" : ""}{current()!.text.slice(Math.max(0, current()!.start - 60), current()!.start)}<Text class="bg-accent font-semibold text-accent-foreground">{current()!.text.slice(current()!.start, current()!.end)}</Text>{current()!.text.slice(current()!.end, current()!.end + 100)}{current()!.text.length > current()!.end + 100 ? "…" : ""}</Text>}</If>
    <Text class="text-xs text-muted-foreground">只查找已载入的正文与代码；定位消息并在此显示匹配片段。{limited() ? "结果达到本机预算，请缩小查询范围。" : "可加载更早消息扩大范围。"}</Text>
  </View>;
}

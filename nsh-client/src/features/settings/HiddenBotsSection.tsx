import { cleanup, Text, View } from "nsh";
import type { AppStore } from "../../app/store";
import { createBotVisibility, hiddenBots, rosterIncomplete } from "../../app/bot-visibility";
import { Button } from "../../ui/Button";
import { Card } from "../../ui/Content";
import { string } from "../contracts";

export function HiddenBotsSection(props: { store: AppStore }) {
  const visibility = createBotVisibility(props.store);
  cleanup(visibility.close);
  const rows = () => hiddenBots(props.store.bots());
  return <If when={rows().length > 0 || rosterIncomplete(props.store.snapshot())}>
    <Card title="已隐藏的 Bot">
      <Text class="text-sm text-muted-foreground">恢复后重新显示在侧栏。恢复前会选中对应 Bot。</Text>
      <If when={rosterIncomplete(props.store.snapshot())}><Text role="alert" class="text-sm text-destructive">Bot 列表尚不完整，已暂停隐藏与恢复；这里不是全部隐藏的 Bot。</Text></If>
      <Each of={rows()} key={row => string(row.id)}>{row => <View class="flex-row items-center gap-2">
        <Text class="min-w-0 flex-1 truncate text-sm text-foreground">{string(row().name, string(row().id))}</Text>
        <Button label={visibility.pending() === row().id ? "正在恢复…" : "恢复显示"} testID={`restore-bot-${string(row().id)}`}
          busy={visibility.pending() === row().id} disabled={!visibility.canChange(string(row().id), false)} onPress={() => { void visibility.change(string(row().id), false); }} />
      </View>}</Each>
    </Card>
  </If>;
}

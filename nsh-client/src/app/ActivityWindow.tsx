import { List, Text, View } from "nsh";
import { displays, Window } from "nsh/desktop";
import type { AppPreferences } from "./preferences";
import type { AppStore } from "./store";
import { string } from "../features/contracts";
import { Button } from "../ui/Button";

export function ActivityWindow(props: { store: AppStore; preferences: AppPreferences }) {
  const position = () => {
    const display = displays().find(item => item.primary) ?? displays()[0];
    if (!display) return { x: 80, y: 40 };
    const cutout = display.cutouts[0];
    return { x: display.bounds.origin.x + (display.bounds.size.width - 360) / 2, y: cutout ? cutout.origin.y + cutout.size.height : display.visibleBounds.origin.y + 4 };
  };
  return <Window id="activity" kind="panel" title="Codync Activity" open={props.preferences.value().activityWindow} defaultSize={{ width: 360, height: 240 }} defaultPosition={position()} frame="none" level="floating" taskbar={false} activate={false} workspaces="all" onOpenChange={({ open }) => { if (!open) props.preferences.update({ activityWindow: false }); }}>
    <View class="flex-1 gap-3 rounded-lg border border-border bg-popover p-3">
      <View desktop={{ windowDrag: true }} class="flex-row items-center gap-2"><Text class="flex-1 text-sm font-semibold text-foreground">Codync</Text><Button label="收起" variant="ghost" onPress={() => props.preferences.update({ activityWindow: false })} /></View>
      <List each={props.store.bots().filter(bot => bot.status !== "idle" || Number(bot.unread) > 0)} keyExtractor={bot => string(bot.id)} estimatedItemSize={52} class="flex-1" empty={<Text class="text-sm text-muted-foreground">{props.store.online() ? "没有待处理工作" : "Host 未连接"}</Text>}>
        {bot => <View class="flex-row items-center gap-2"><View class="flex-1 gap-1"><Text class="text-sm text-foreground">{string(bot().name)}</Text><Text class="text-xs text-muted-foreground truncate">{string(bot().activity) || string(bot().status)}</Text></View><Button label="打开" variant="ghost" onPress={() => { props.store.page.set("bots"); void props.store.select(string(bot().id)); Window.get("main")?.focus(); }} /></View>}
      </List>
    </View>
  </Window>;
}

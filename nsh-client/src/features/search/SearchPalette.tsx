import { cleanup, effect, keymap, List, signal, Text, View, type InputRef } from "nsh";
import { Dialog, Input } from "nsh/base";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { searchPalette, type SearchPaletteItem } from "./model";

export function SearchPalette(props: {
  items: SearchPaletteItem[];
  label: string;
  empty: string;
  partial: boolean;
  onClose: () => void;
}) {
  const query = signal("");
  const active = signal(0);
  const composing = signal(false);
  const rows = () => searchPalette(props.items, query());
  let input: InputRef | undefined;
  const choose = (index = active()) => {
    const item = rows().items[index];
    if (!item) return;
    props.onClose();
    item.pick();
  };
  const unbind = keymap.bind("mod+k", () => {
    query.set("");
    active.set(0);
    input?.focus();
  });
  cleanup(unbind);
  effect(() => {
    query();
    active.set(0);
  });
  return <Dialog open accessibilityLabel={props.label} animation="fade" backdropClass="bg-transparent"
    class="m-auto w-[640px] max-w-full max-h-[90%] gap-2 overflow-hidden rounded-lg border border-border bg-popover shadow-lg"
    onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
    <View class="flex-row items-center gap-3 border-b border-border px-4 py-3">
      <Icon name="search" />
      <Input ref={value => { input = value; }} testID="search-palette-input" accessibilityLabel={props.label}
        value={query()} placeholder={props.label} maxLength={256} autoFocus autoCorrect={false}
        captureKeys={["arrowup", "arrowdown", "enter", "escape"]}
        onCompositionChange={event => composing.set(event.composing)}
        onChange={({ value }) => query.set(value)}
        onKeyDown={event => {
          if (composing()) return;
          if (event.key === "ArrowDown") active.set(Math.max(0, Math.min(active() + 1, rows().items.length - 1)));
          else if (event.key === "ArrowUp") active.set(Math.max(active() - 1, 0));
          else if (event.key === "Enter") choose();
          else if (event.key === "Escape") props.onClose();
        }}
        class="min-w-0 flex-1 bg-transparent text-base text-popover-foreground placeholder:text-muted-foreground outline-none" />
      <Text class="text-xs text-muted-foreground">ESC</Text>
    </View>
    <Text role="summary" testID="search-palette-count" class="px-4 pt-2 text-xs text-muted-foreground">{rows().total} 项结果</Text>
    <If when={props.partial}><Text role="summary" testID="search-palette-partial" class="px-4 pt-2 text-xs text-muted-foreground">仅搜索当前已载入的数据，列表可能不完整。</Text></If>
    <If when={rows().limited}><Text role="summary" class="px-4 pt-2 text-xs text-muted-foreground">结果较多；仅显示前 100 项，请缩小查询范围。</Text></If>
    <List testID="search-palette-results" each={rows().items} keyExtractor={item => item.key} estimatedItemSize={56}
      class="h-80 min-h-0" contentClass="gap-1 p-2"
      empty={<Text class="px-3 py-8 text-center text-sm text-muted-foreground">{props.empty}</Text>}>
      {(item, index) => <Button testID={`search-result-${index()}`} label={item().title} selected={index() === active()}
        variant="ghost" onPress={() => choose(index())}>
        <View class="min-w-0 flex-1 items-start"><Text class="truncate text-sm text-foreground">{item().title}</Text>
          {item().subtitle ? <Text class="truncate text-xs text-muted-foreground">{item().subtitle}</Text> : null}</View>
      </Button>}
    </List>
  </Dialog>;
}

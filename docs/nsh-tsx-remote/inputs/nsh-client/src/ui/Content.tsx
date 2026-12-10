import type { JSX } from "nsh";
import { openUrl, Text, View } from "nsh";
import { TextView } from "nsh/base";

export function Empty(props: { title: string; description?: string; children?: JSX.Element }) {
  return <View class="flex-1 items-center justify-center gap-3 p-8">
    <Text class="text-base font-semibold text-foreground">{props.title}</Text>
    <If when={props.description}><Text class="max-w-md text-center text-sm text-muted-foreground">{props.description}</Text></If>
    {props.children}
  </View>;
}

export function Card(props: { title?: string; children?: JSX.Element }) {
  return <View class="gap-3 rounded-lg border border-border bg-card p-4">
    <If when={props.title}><Text role="header" class="text-sm font-semibold text-card-foreground">{props.title}</Text></If>
    {props.children}
  </View>;
}

export function Badge(props: { text: string }) {
  return <View class="self-start rounded-sm bg-secondary px-2 py-0.5"><Text class="text-xs text-secondary-foreground">{props.text}</Text></View>;
}

export function Markdown(props: { text: string }) {
  return <TextView markdown={props.text} selectable class="text-sm text-foreground"
    classes={{ paragraph: "text-sm", code: "rounded-md border border-border bg-muted p-3 text-xs", link: "text-primary" }}
    onLinkPress={({ url }) => { if (/^https?:\/\//i.test(url)) void openUrl(url); }} />;
}

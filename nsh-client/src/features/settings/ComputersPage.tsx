import { Scroll, Text, View } from "nsh";
import type { AppStore } from "../../app/store";
import { Button } from "../../ui/Button";
import { Card } from "../../ui/Content";
import { string } from "../contracts";

export function ComputersPage(props: { store: AppStore }) {
  return <View class="flex-1 min-w-0">
    <View desktop={{ windowDrag: true }} class="h-14 flex-row items-center border-b border-border px-5"><Text role="header" class="text-base font-semibold text-foreground">Computers</Text></View>
    <Scroll class="flex-1" contentClass="gap-5 p-7">
      <Card title={process.platform === "macos" ? "This Mac" : "This computer"}>
        <Text class="text-sm text-foreground">{props.store.online() ? "已连接" : string(props.store.snapshot().hostStatus, "尚未连接本机 Host")}</Text>
        <If when={props.store.snapshot().hostVersion}><Text class="text-sm text-muted-foreground">Host {string(props.store.snapshot().hostVersion)}</Text></If>
        <If when={props.store.fault()}><Text role="alert" class="text-sm text-destructive">{props.store.fault()}</Text></If>
        <View class="flex-row gap-2"><If when={props.store.state().connected !== true} else={<Button label={props.store.connectionAction() === "refresh" ? "正在刷新…" : "刷新连接"} busy={props.store.connectionAction() === "refresh"} disabled={!!props.store.connectionAction()} onPress={() => void props.store.refresh()} />}><Button label={props.store.connectionAction() === "connect" ? "正在连接…" : "连接本机 Host"} variant="primary" busy={props.store.connectionAction() === "connect"} disabled={!!props.store.connectionAction()} onPress={() => void props.store.connect()} /></If></View>
        <Text class="text-sm text-muted-foreground">连接使用本机已有的 Host 配置，连接状态由本机服务确认。</Text>
      </Card>
      <Card title="Over SSH"><Text class="text-sm text-muted-foreground">当前原生 Remote 契约将 SSH 标记为 unsupported；不会显示为可用连接。</Text><Button label="远程连接与账户" onPress={() => props.store.page.set("remote")} /></Card>
      <Card title="Codync Cloud"><Text class="text-sm text-muted-foreground">远程账户服务默认关闭；进入后需显式启用，不会在启动或页面读取时恢复账户、访问 Host 或 Cloud。</Text><Button label="远程连接与账户" onPress={() => props.store.page.set("remote")} /></Card>
    </Scroll>
  </View>;
}

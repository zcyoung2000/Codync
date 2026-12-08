import { cleanup, Notifications, openUrl, Scroll, signal, Text, View } from "nsh";
import { Application } from "nsh/desktop";
import type { AppPreferences } from "../../app/preferences";
import type { AppStore } from "../../app/store";
import { Button } from "../../ui/Button";
import { Card } from "../../ui/Content";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { string } from "../contracts";
import { UpdatesPanel } from "./UpdatesPanel";
import { HiddenBotsSection } from "./HiddenBotsSection";

export interface LoginItemSettings {
  read(): Promise<boolean>;
  write(enabled: boolean): Promise<void>;
}

type LoginItemState = "loading" | "ready" | "error";
const errorMessage = (error: unknown) => error instanceof Error ? error.message : String(error);

export function SettingsPage(props: { store: AppStore; preferences: AppPreferences; loginItemSettings?: LoginItemSettings }) {
  const section = signal("general");
  const permission = signal("");
  const supportNotice = signal("");
  const launchAtLogin = signal(false);
  const loginItemState = signal<LoginItemState>("loading");
  const loginItemError = signal("");
  const changingLogin = signal(false);
  const loginItems = props.loginItemSettings ?? {
    read: () => Application.launchAtLogin(),
    write: (enabled: boolean) => Application.setLaunchAtLogin(enabled),
  };
  let alive = true;
  let loginRequest = 0;
  cleanup(() => { alive = false; loginRequest++; });
  const readLoginItem = async () => {
    const request = ++loginRequest;
    loginItemState.set("loading");
    loginItemError.set("");
    try {
      const enabled = await loginItems.read();
      if (!alive || request !== loginRequest) return;
      launchAtLogin.set(enabled);
      loginItemState.set("ready");
    } catch (error) {
      if (!alive || request !== loginRequest) return;
      loginItemState.set("error");
      loginItemError.set(errorMessage(error));
    }
  };
  void readLoginItem();
  const setLoginItem = async (enabled: boolean) => {
    if (changingLogin() || loginItemState() !== "ready") return;
    const request = ++loginRequest;
    changingLogin.set(true);
    loginItemError.set("");
    try {
      await loginItems.write(enabled);
      const confirmed = await loginItems.read();
      if (!alive || request !== loginRequest) return;
      launchAtLogin.set(confirmed);
      loginItemState.set("ready");
    } catch (error) {
      if (!alive || request !== loginRequest) return;
      loginItemState.set("error");
      loginItemError.set(`登录启动状态未确认：${errorMessage(error)}`);
    } finally {
      if (alive && request === loginRequest) changingLogin.set(false);
    }
  };
  const notifications = async (enabled: boolean) => {
    if (!enabled) { props.preferences.update({ notifyReplies: false }); return; }
    try { const result = await Notifications.requestPermission(); permission.set(result === "granted" ? "通知已启用。" : `系统通知状态：${result}`); props.preferences.update({ notifyReplies: result === "granted" }); }
    catch (error) { permission.set(String(error)); }
  };
  const openSupport = async (url: string) => {
    supportNotice.set("");
    try {
      const result = await openUrl(url);
      supportNotice.set(result.opened ? "已在外部打开链接。" : "系统未能打开此链接。");
    } catch (error) { supportNotice.set(`无法打开链接：${errorMessage(error)}`); }
  };
  return <View class="flex-1 min-w-0 flex-row">
    <View class="w-48 gap-2 border-r border-border bg-card px-3 pt-5">
      <Text role="header" class="px-3 pb-4 text-base font-semibold text-foreground">Settings</Text>
      <Text class="px-3 text-xs text-muted-foreground">Personal</Text>
      <Button label="通用" selected={section() === "general"} variant="ghost" onPress={() => section.set("general")} />
      <Button label="语音聊天" selected={section() === "voice"} variant="ghost" onPress={() => section.set("voice")} />
      <Text class="px-3 pt-5 text-xs text-muted-foreground">{process.platform === "macos" ? "This Mac" : "This computer"}</Text>
      <Button label="电脑操作" selected={section() === "access"} variant="ghost" onPress={() => section.set("access")} />
      <Button label="更新" selected={section() === "updates"} variant="ghost" onPress={() => section.set("updates")} />
    </View>
    <Scroll class="flex-1 min-w-0" contentClass="gap-5 p-7">
      <If when={section() === "general"}>
        <Text role="header" class="text-lg font-semibold text-foreground">通用</Text>
        <Card title="外观">
          <Select label="主题" value={props.preferences.value().appearance} items={[{ value: "system", title: "跟随系统" }, { value: "light", title: "浅色" }, { value: "dark", title: "深色" }]} onChange={value => { if (value === "system" || value === "light" || value === "dark") props.preferences.update({ appearance: value }); }} />
          <Text class="text-sm text-muted-foreground">菜单、窗口和控件跟随所选主题。</Text>
        </Card>
        <Card title="聊天列表"><Switch label="按分组展示 Bot" checked={props.preferences.value().groupBots} onChange={groupBots => props.preferences.update({ groupBots })} /></Card>
        <HiddenBotsSection store={props.store} />
        <Card title="通知与活动"><Switch label="回复通知" checked={props.preferences.value().notifyReplies} onChange={enabled => void notifications(enabled)} /><If when={permission()}><Text role="summary" class="text-sm text-muted-foreground">{permission()}</Text></If><Switch label="显示活动浮窗" checked={props.preferences.value().activityWindow} onChange={activityWindow => props.preferences.update({ activityWindow })} /></Card>
        <Card title="系统">
          <Switch label="登录时打开" checked={launchAtLogin()} disabled={changingLogin() || loginItemState() !== "ready"} onChange={enabled => { void setLoginItem(enabled); }} />
          <Text testID="launch-at-login-state" role="summary" class="text-sm text-muted-foreground">
            {loginItemState() === "loading" ? "正在读取登录启动状态…" : loginItemState() === "error" ? "登录启动状态未确认。" : `登录时打开：${launchAtLogin() ? "已启用" : "未启用"}`}
          </Text>
          <If when={loginItemState() === "error"}>
            <View class="flex-row flex-wrap items-center gap-2">
              <Text role="alert" class="min-w-0 flex-1 text-sm text-destructive">{loginItemError()}</Text>
              <Button label="重试读取" disabled={changingLogin()} onPress={() => { void readLoginItem(); }} />
            </View>
          </If>
          <Text class="text-sm text-muted-foreground">登录启动仅在已安装的应用中可用。</Text>
        </Card>
        <Card title="支持">
          <Button label="帮助与文档" variant="ghost" onPress={() => { void openSupport("https://github.com/leepokai/codync#readme"); }} />
          <Button label="报告问题" variant="ghost" onPress={() => { void openSupport("https://github.com/leepokai/codync/issues"); }} />
          <Button label="获取移动版" variant="ghost" onPress={() => { void openSupport("https://apps.apple.com/app/id6760984418"); }} />
          <If when={supportNotice()}><Text role={supportNotice().startsWith("无法") || supportNotice().startsWith("系统未能") ? "alert" : "summary"} class={`text-sm ${supportNotice().startsWith("无法") || supportNotice().startsWith("系统未能") ? "text-destructive" : "text-muted-foreground"}`}>{supportNotice()}</Text></If>
        </Card>
        <If when={props.preferences.error()}><Text role="alert" class="text-sm text-destructive">{props.preferences.error()}</Text></If>
      </If>
      <If when={section() === "voice"}>
        <Text role="header" class="text-lg font-semibold text-foreground">语音聊天</Text>
        <Text class="text-sm text-muted-foreground">在聊天输入区使用系统听写，在对话工具栏朗读回复。麦克风权限由系统在首次听写时询问。</Text>
        <Text class="text-sm text-muted-foreground">实时通话与音频设备选择尚未接入。</Text>
      </If>
      <If when={section() === "access"}>
        <Text role="header" class="text-lg font-semibold text-foreground">电脑操作</Text>
        <Card title="授权范围"><Text class="text-sm text-muted-foreground">Bot 的电脑操作权限在 Bot 设置中单独配置。屏幕授权和实时控制尚未接入此客户端。</Text></Card>
      </If>
      <If when={section() === "updates"}>
        <UpdatesPanel />
        <Text class="text-sm text-muted-foreground">Host {string(props.store.snapshot().hostVersion, "尚未连接")}</Text>
      </If>
    </Scroll>
  </View>;
}

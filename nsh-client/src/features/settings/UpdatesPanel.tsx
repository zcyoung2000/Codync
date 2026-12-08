import { openUrl, signal, Text, View } from "nsh";
import { checkForUpdate, downloadUpdate, installAndRestart, shellInfo, type AppUpdate } from "nsh/updater";
import { Button } from "../../ui/Button";
import { Card, Markdown } from "../../ui/Content";

export function UpdatesPanel() {
  const update = signal<AppUpdate | null>(null);
  const busy = signal(false);
  const ready = signal(false);
  const progress = signal("");
  const notice = signal("");
  const check = async () => {
    if (busy()) return;
    busy.set(true); notice.set(""); ready.set(false);
    try { const result = await checkForUpdate(); update.set(result); notice.set(result ? `可更新到 ${result.version}` : "没有可用更新。开发运行和未配置更新源的构建不会检查发布版本。"); }
    catch (failure) { notice.set(String(failure)); }
    finally { busy.set(false); }
  };
  const download = async () => {
    if (busy() || !update()?.canInstall) return;
    busy.set(true);
    try { await downloadUpdate(value => progress.set(value.total ? `已下载 ${Math.round(value.received / value.total * 100)}%` : `已下载 ${(value.received / 1024 / 1024).toFixed(1)} MiB`)); ready.set(true); notice.set("更新已下载并通过框架校验，可重新启动安装。"); }
    catch (failure) { notice.set(String(failure)); }
    finally { busy.set(false); }
  };
  return <View class="gap-4"><Text role="header" class="text-lg font-semibold text-foreground">更新</Text><Card title="Codync NSH"><Text class="text-sm text-foreground">{shellInfo().version || "开发构建"}</Text><Text class="text-sm text-muted-foreground">NSH 负责验证更新签名、版本、归档大小和 SHA-256。</Text><Button label={busy() ? "正在处理…" : "检查更新"} disabled={busy()} onPress={() => void check()} /></Card>
    <If when={notice()}><Text role="summary" class="text-sm text-muted-foreground">{notice()}</Text></If>
    <If when={update()}><Card title={`版本 ${update()?.version}`}><Markdown text={update()?.notes ?? ""} /><If when={progress()}><Text class="text-xs text-muted-foreground">{progress()}</Text></If>
      <If when={update()?.canInstall} else={<Button label="打开下载页面" onPress={() => { const url = update()?.url; if (url && /^https:\/\//.test(url)) void openUrl(url); }} />}>
        <If when={ready()} else={<Button label="下载更新" disabled={busy()} onPress={() => void download()} />}><Button label="重新启动并安装" disabled={busy()} onPress={() => { busy.set(true); void installAndRestart().catch(failure => { notice.set(String(failure)); busy.set(false); }); }} /></If>
      </If>
    </Card></If>
  </View>;
}

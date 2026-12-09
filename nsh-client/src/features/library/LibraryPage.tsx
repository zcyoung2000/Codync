import { Image, List, Scroll, Text, View, WebView, cleanup, computed, effect, signal, untracked } from "nsh";
import type { FeatureClient } from "../contracts";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { Tabs } from "../../ui/Tabs";
import { Select } from "../../ui/Select";
import { Menu } from "../../ui/Menu";
import { Dialog } from "../../ui/Dialog";
import { Badge, Card, Empty } from "../../ui/Content";
import { Icon } from "../../ui/Icon";
import { canSaveBotFile, dateGroup, isImage, sameFile, type FileItem, type Filter, type Item } from "./model";
import { HTMLPreview } from "./HTMLPreview";
import { IsolatedHTMLPreview } from "./IsolatedHTMLPreview";
import { ArtifactContainer } from "codync-artifact-view";
import type { Document } from "./io";
import { LibraryStore, type ImageState, type LibraryState } from "./store";

type State = () => LibraryState;
type Row = { kind: "group"; key: string; title: string } | { kind: "item"; key: string; item: Item };
const kinds = [{ id: "all", title: "全部" }, { id: "artifact", title: "产物" }, { id: "file", title: "Bot 文件" }, { id: "attachment", title: "用户附件" }];

function size(bytes: number): string { return bytes >= 1048576 ? `${(bytes / 1048576).toFixed(1)} MiB` : bytes >= 1024 ? `${(bytes / 1024).toFixed(1)} KiB` : `${bytes} B`; }

export function LibraryPage(props: { client: FeatureClient }) {
  const revision = signal(0);
  const store = new LibraryStore(props.client, () => revision.update(value => value + 1));
  const state: State = () => { revision(); return store.state; };
  effect(() => {
    const botId = props.client.botId(); const online = props.client.online();
    untracked(() => store.context(botId, online));
  });
  cleanup(() => store.dispose());
  const rows = computed<Row[]>(() => {
    const current = state(); const output: Row[] = []; let previous = "";
    for (const item of current.items) {
      if (current.filter !== "all" && current.filter !== item.kind) continue;
      const group = dateGroup(item.at, Date.now());
      if (group !== previous) { output.push({ kind: "group", key: `group:${group}`, title: group }); previous = group; }
      output.push({ kind: "item", key: item.key, item });
    }
    return output;
  });
  const workspaces = () => state().selected || state().wanted ? [`${state().botId}:${state().wanted}:${store.scope()}`] : [];
  return <View testID="library-page" class="flex-1 min-h-0 min-w-0 bg-background">
    <If when={!state().online || !state().botId} else={
      <View class="flex-1 min-h-0 min-w-0">
        <If when={workspaces().length === 0}>
          <View class="gap-4 border-b border-border px-5 pt-5 pb-3">
            <View class="flex-row items-center justify-between gap-3">
              <View class="flex-row items-center gap-2"><Icon name="library" size="md" /><Text role="header" class="text-lg font-semibold text-foreground">Library</Text><Badge text={`${state().items.length} 项`} /></View>
              <Button label="刷新 Library" busy={!!state().busy} disabled={!!state().busy} onPress={() => store.refresh()} testID="library-refresh" />
            </View>
            <Text class="text-sm text-muted-foreground">产物、Bot 文件与聊天附件，集中在这里。</Text>
          </View>
          <Tabs label="Library 分类" value={state().filter} items={kinds} onChange={value => store.filter(value as Filter)} />
        </If>
        <If when={!!state().error}><View class="mx-4 mt-3 rounded-md border border-destructive p-3"><Text role="alert" testID="library-error" class="text-sm text-destructive">{state().error ?? ""}</Text></View></If>
        <If when={!!state().busy}><Text role="summary" class="px-5 py-2 text-xs text-muted-foreground">{state().busy ?? ""}</Text></If>
        <If when={!!state().notice}><Text role="summary" class="px-5 py-2 text-xs text-muted-foreground">{state().notice}</Text></If>
        <If when={workspaces().length === 0}>
          <List testID="library-list" each={rows()} keyExtractor={row => row.key} estimatedItemSize={104} class="flex-1 min-h-0" contentClass="p-4 gap-2"
            empty={<Empty title={state().loaded ? "这里还没有内容" : "尚未读取 Library"} description={state().loaded ? "发布的产物、Bot 共享文件和用户附件会出现在这里。" : "读取失败时可点击刷新重试。"} />}>
            {row => <If when={row().kind === "group"} else={<ItemRow item={() => (row() as Extract<Row, { kind: "item" }>).item} store={store} state={state} />}>
              <Text class="pt-3 pb-1 text-xs font-semibold text-muted-foreground">{(row() as Extract<Row, { kind: "group" }>).title}</Text>
            </If>}
          </List>
          <FilePreview store={store} state={state} />
        </If>
        <Each of={workspaces()}>{workspace => <ArtifactWorkspace store={store} state={state} workspace={workspace()} />}</Each>
      </View>
    }><Empty title="Library" description="连接 Host 并选择一个 Bot 后，可查看这个聊天的产物与文件。" /></If>
  </View>;
}

function ItemRow(props: { item: () => Item; store: LibraryStore; state: State }) {
  const title = () => { const item = props.item(); return item.kind === "artifact" ? item.artifact.title : item.name; };
  const kind = () => props.item().kind === "artifact" ? "产物" : props.item().kind === "file" ? "Bot 文件" : "用户附件";
  const picture = () => { const item = props.item(); const image = props.state().image; return item.kind !== "artifact" && image && sameFile(item, image.target) ? image : null; };
  const canOpen = () => { const item = props.item(); return item.kind === "artifact" || item.kind === "file" && !!item.sha256 && item.size <= 20 * 1048576 || item.kind === "attachment" && isImage(item); };
  const saving = () => props.state().botFileSave;
  const ownSave = () => { const item = props.item(); return item.kind === "file" && !!saving() && sameFile(item, saving()!.target); };
  const saveLabel = () => ownSave() ? saving()?.phase === "cancelRequested" ? "等待取消结果…" : "取消文件保存" : "保存文件";
  const open = () => {
    const item = props.item();
    if (item.kind === "artifact") props.store.open(item.artifact); else props.store.preview(item);
  };
  return <View class="gap-2 rounded-lg border border-border bg-card p-4" testID={`library-row:${props.item().key}`}>
    <View class="flex-row items-center gap-3">
      <If when={!!picture()} else={<Icon name={props.item().kind === "artifact" ? "library" : "attach"} />}>
        <Each of={picture() ? [picture()!.url] : []}>{url => <PictureView url={url()} picture={picture} store={props.store} large={false} />}</Each>
      </If>
      <View class="flex-1 min-w-0 gap-1">
        <Text class="text-sm font-medium text-card-foreground">{title()}</Text>
        <Text class="text-xs text-muted-foreground">{kind()} · {size(props.item().kind === "artifact" ? (props.item() as Extract<Item, { kind: "artifact" }>).artifact.size : (props.item() as FileItem).size)} · {new Date(props.item().at).toLocaleDateString()}</Text>
      </View>
      <Button label={props.item().kind === "artifact" ? "打开产物" : "预览"} disabled={!canOpen() || !props.state().loaded || !!props.state().busy} onPress={open} />
      <If when={props.item().kind === "file"}>
        <Button label={saveLabel()} disabled={ownSave() ? saving()?.phase === "cancelRequested"
          : !!saving() || !props.store.client.saveBotFile || !props.state().online || !props.state().loaded || !canSaveBotFile(props.item() as FileItem)}
          onPress={() => { const item = props.item(); if (ownSave()) props.store.cancelBotFileSave(); else if (item.kind === "file") void props.store.saveBotFile(item); }} />
      </If>
      <Menu label="Library 项目操作" icon="more" items={[{ label: props.item().kind === "artifact" ? "查看并编辑标题" : "查看文件", disabled: !canOpen() || !props.state().loaded || !!props.state().busy, onSelect: open }]} />
    </View>
    <If when={!canOpen()}><Text class="text-xs text-muted-foreground">{props.item().kind === "attachment" ? "此附件仅显示名称和大小；图片预览支持 20 MiB 内的 PNG、JPEG、GIF 和 WebP。" : "此文件超出内存读取预算或缺少可校验元数据。"}</Text></If>
  </View>;
}

function ArtifactWorkspace(props: { store: LibraryStore; state: State; workspace: string }) {
  const artifactId = props.state().wanted;
  const botId = props.state().botId;
  const epoch = props.store.scope();
  const current = () => !!botId && !!artifactId && props.store.workspace(botId, artifactId, epoch);
  const mode = signal("page");
  const height = signal("2400");
  const available = signal<boolean | null>(null);
  let alive = true;
  cleanup(() => { alive = false; });
  void WebView.available().then(value => { if (alive) available.set(value); }, () => { if (alive) available.set(false); });
  const document = (): Document | null => current() ? props.state().document : null;
  const pages = () => {
    const value = document();
    return value ? [`${value.artifact.id}:${value.artifact.sha256}:${value.artifact.updatedAt}:${value.artifact.rev}:${value.artifact.title}:${height()}`] : [];
  };
  const lock = () => { props.state(); return props.store.renameLock(); };
  const sendLock = () => { props.state(); return props.store.sendLock(); };
  const save = () => props.state().artifactSave;
  const opening = () => props.state().artifactOpen;
  const saveLabel = () => save()?.phase === "cancelRequested" ? "等待系统面板关闭…"
    : save() ? save()?.artifactId === props.state().selected?.id ? "取消保存" : "等待上一个保存结束…" : "保存为 HTML";
  return <View testID="library-artifact-viewer" class="flex-1 min-h-0 min-w-0 gap-3 p-4">
    <View class="flex-row items-center justify-between gap-3">
      <Button label="返回 Library" variant="ghost" onPress={() => { if (props.store.scope() === epoch) props.store.closeArtifact(); }} />
      <Button label={saveLabel()} disabled={save()?.phase === "cancelRequested" || !!save() && save()?.artifactId !== props.state().selected?.id || !save() && !props.state().online}
        onPress={() => save() ? props.store.cancelArtifactSave() : void props.store.saveArtifact()} />
      <Button label={opening()?.phase === "cancelRequested" ? "等待取消打开…" : opening() ? "取消打开" : "在浏览器中打开"}
        disabled={opening()?.phase === "cancelRequested" || !!opening() && opening()?.artifactId !== props.state().selected?.id
          || !opening() && (!props.store.client.openArtifactInBrowser || !props.state().online || !props.state().loaded)}
        onPress={() => { if (current()) { if (opening()) props.store.cancelArtifactOpen(); else void props.store.openArtifactInBrowser(); } }} />
      <Button label="刷新产物" disabled={!!props.state().busy} onPress={() => { if (props.store.scope() === epoch) props.store.refresh(); }} />
    </View>
    <If when={!!props.state().selected} else={<Empty title="正在查找当前产物" description="从真实 Library 解析当前版本后再读取内容。" />}>
      <View class="gap-2">
        <Field label="Artifact 标题" testID="library-title" value={props.state().title} disabled={lock()?.outcome === "pending"}
          onChange={value => { if (current()) props.store.title(value); }} description={props.state().conflict ? "远端标题已变化；本地草稿仍保留，请核对后保存。" : undefined} />
        <View class="flex-row flex-wrap gap-2">
          <Button label="保存标题" variant="primary" disabled={!!props.state().busy || !props.state().loaded || !!lock() || !props.state().title.trim() || props.state().title.trim() === props.state().selected?.title} onPress={() => { if (current()) void props.store.rename(); }} />
          <Button label="取消标题修改" disabled={lock()?.outcome === "pending"} onPress={() => { if (current()) props.store.cancelTitle(); }} />
          <Badge text={`${size(props.state().selected?.size ?? 0)} · ${props.state().document ? "SHA-256 已校验" : "内容未就绪"}`} />
        </View>
        <If when={lock()?.outcome === "unknown"}>
          <Text role="alert" class="text-sm text-destructive">{lock()?.message ?? "标题修改结果未确认"}</Text>
          <View class="flex-row flex-wrap gap-2">
            <Button label="核对当前标题" disabled={!!props.state().busy} onPress={() => { if (current()) void props.store.reconcileRename(); }} />
            <Button label="我已核对，恢复编辑" disabled={!lock()?.observed || !!props.state().busy} onPress={() => { if (current()) props.store.acknowledgeRename(); }} />
          </View>
        </If>
      </View>
      <Tabs label="产物显示方式" value={mode()} items={[{ id: "page", title: "静态网页" }, ...(ArtifactContainer.available() ? [{ id: "interactive", title: "交互网页（离线）" }] : []), { id: "source", title: "源码" }]} onChange={mode.set} />
      <If when={!!props.state().document} else={<Empty title={props.state().busy ? "正在读取当前版本" : "此版本内容尚未就绪"} description="读取失败或版本更新后，可刷新重新核对。" />}>
        <If when={mode() === "source"}><Scroll testID="library-source" class="flex-1 min-h-0 rounded-md border border-border p-3"><Text style={{ userSelect: "text" }} class="text-xs text-foreground">{props.state().document?.html.slice(0, 24000) ?? ""}</Text><Text class="text-xs text-muted-foreground">源码最多显示前 24,000 字符。</Text></Scroll></If>
        <If when={mode() === "interactive"}>
          <Text class="text-xs text-muted-foreground">支持文档内脚本和交互。外部资源、联网请求、链接跳转和表单均禁用；内容没有应用接口或本地文件权限。</Text>
          <Each of={pages()}>{page => <IsolatedHTMLPreview document={document()!} current={() => pages().includes(page()) ? document() : null} />}</Each>
        </If>
        <If when={mode() === "page"}>
          <View class="flex-1 min-h-0 gap-2">
            <Select label="网页画布高度" value={height()} items={[1200, 2400, 4800, 9600, 12000].map(value => ({ value: String(value), title: `${value} px` }))} onChange={value => height.set(value ?? "2400")} />
            <Text class="text-xs text-muted-foreground">受限静态网页：脚本、外部资源、链接、表单与嵌入内容均禁用。可滚动和缩放查看，较长文档可增高画布。</Text>
            <Each of={pages()}>{page => <HTMLPreview document={document()!} current={() => pages().includes(page()) ? document() : null} height={Number(height())} available={available()} />}</Each>
          </View>
        </If>
      </If>
      <If when={!!props.state().selected?.entryId}>
        <View class="gap-2 border-t border-border pt-3">
          <If when={props.store.hasComposer()} else={<Text class="text-xs text-muted-foreground">关于此产物的消息输入框等待现有草稿与发送链路接入。</Text>}>
            <Field label="关于此产物的消息" multiline value={props.state().composer} onChange={text => { if (current()) props.store.composer(text); }} placeholder="向 Bot 描述你希望如何修改这个产物…" />
            <View class="flex-row items-center justify-between gap-2"><Text class="text-xs text-muted-foreground">独立于主聊天草稿 · 引用当前产物卡片</Text><Button label="发送产物消息" variant="primary" disabled={!props.state().loaded || !!sendLock() || !props.state().composer.trim()} onPress={() => { if (current()) void props.store.send(); }} /></View>
            <If when={!!sendLock()}><Text role="summary" class="text-xs text-muted-foreground">{sendLock()?.message ?? ""}</Text></If>
            <If when={sendLock()?.outcome === "unknown"}><Button label="核对发送回执" disabled={!sendLock()?.id || sendLock()?.reconciling} onPress={() => { if (current()) void props.store.reconcileSend(); }} /></If>
          </If>
        </View>
      </If>
    </If>
  </View>;
}

function PictureView(props: { url: string; picture: () => ImageState | null; store: LibraryStore; large: boolean }) {
  const url = props.url; const request = props.picture()?.request ?? -1;
  const width = () => { const picture = props.picture(); return picture ? picture.width * Math.min(1, (props.large ? 460 : 160) / picture.width, (props.large ? 320 : 112) / picture.height) : 0; };
  const height = () => { const picture = props.picture(); return picture ? width() * picture.height / picture.width : 0; };
  return <Image src={url} accessibilityLabel={props.large ? "Library 附件大图" : "Library 附件缩略图"}
    style={{ width: width(), height: height(), objectFit: "contain" }}
    onLoad={({ size }) => props.store.decoded(url, request, size.width, size.height)}
    onError={() => props.store.imageError(url, request)} />;
}

function PictureZoom(props: { url: string; picture: () => ImageState | null; store: LibraryStore }) {
  const url = props.url; const request = props.picture()?.request ?? -1;
  let alive = true; cleanup(() => { alive = false; });
  return <Scroll testID="library-image-scroll" style={{ height: 360 }} minimumZoomScale={1} maximumZoomScale={4} centerContent zoomScale={props.picture()?.zoom ?? 1}
    onScroll={({ zoomScale }) => { if (alive) props.store.imageScale(url, request, zoomScale); }}>
    <PictureView url={url} picture={props.picture} store={props.store} large />
  </Scroll>;
}

function FilePreview(props: { store: LibraryStore; state: State }) {
  const picture = () => props.state().image;
  return <View class="shrink-0 gap-2 px-4 pb-3">
    <Each of={picture() ? [picture()!.url] : []}>{url => <Card title={picture()?.target.name ?? "图片附件"}>
      <View class="flex-row items-center gap-3">
        <Scroll class="max-h-32 max-w-48"><PictureView url={url()} picture={picture} store={props.store} large={false} /></Scroll>
        <View class="flex-1 min-w-0 gap-2"><Text class="text-xs text-muted-foreground">{picture()?.decoded ? "原生图片已解码" : "等待原生图片解码"} · {picture()?.width ?? 0} × {picture()?.height ?? 0}</Text><Text class="text-xs text-muted-foreground">{picture()?.target.kind === "attachment" ? "附件分块与大小已核对；官方没有附件 hash。" : "Bot 文件 SHA-256 已校验。"}</Text><View class="flex-row gap-2"><Button label="查看大图" onPress={() => props.store.enlarge(true)} /><Button label="关闭图片" variant="ghost" onPress={() => props.store.closeFile()} /></View></View>
      </View>
      <Dialog title="Library 图片" open={picture()?.large ?? false} onOpenChange={open => props.store.enlarge(open)} footer={<Button label="关闭大图" onPress={() => props.store.enlarge(false)} />}>
        <Text class="text-sm text-popover-foreground">{picture()?.target.name ?? ""}</Text>
        <PictureZoom url={url()} picture={picture} store={props.store} />
        <View class="flex-row items-center gap-2"><Button label="缩小图片" disabled={(picture()?.zoom ?? 1) <= 1} onPress={() => props.store.zoom(-1)} /><Text class="text-sm text-popover-foreground">{(picture()?.zoom ?? 1).toFixed(1)}×</Text><Button label="放大图片" disabled={(picture()?.zoom ?? 1) >= 4} onPress={() => props.store.zoom(1)} /></View>
      </Dialog>
    </Card>}</Each>
    <If when={!!props.state().file}><Card title={props.state().file?.target.name ?? "Bot 文件"}><Text class="text-xs text-muted-foreground">完整内容与 SHA-256 已校验；仅内存预览，未保存。</Text><Scroll class="max-h-40"><Text style={{ userSelect: "text" }} class="text-xs text-foreground">{props.state().file?.text ?? "此格式不做内联预览。"}</Text></Scroll><Button label="关闭文件预览" variant="ghost" onPress={() => props.store.closeFile()} /></Card></If>
  </View>;
}

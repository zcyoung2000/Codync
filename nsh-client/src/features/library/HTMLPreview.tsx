import { Text, View, WebView, cleanup, signal } from "nsh";
import { Badge, Empty } from "../../ui/Content";
import type { Document } from "./io";
import { DocumentLease, safeHTML } from "./safe-html";
import { ArtifactContainer } from "codync-artifact-view";
import { ArtifactSurface } from "./IsolatedHTMLPreview";

export function HTMLPreview(props: { document: Document; current: () => Document | null; height: number; available: boolean | null }) {
  const document = props.document;
  const lease = new DocumentLease(document, props.current);
  const loaded = signal(false);
  const error = signal<string | null>(null);
  let html = "";
  try { html = safeHTML(document.html, props.height); }
  catch (reason) { error.set(reason instanceof Error ? reason.message : "HTML 容器内容无效"); }
  cleanup(() => lease.dispose());
  return <View class="flex-1 min-h-0 gap-2">
    <Badge text={loaded() ? "网页已载入" : "网页尚未确认载入"} />
    <If when={!!error()}><Text role="alert" class="text-sm text-destructive">{error() ?? ""}</Text></If>
    <If when={!!html && ArtifactContainer.available()} else={<If when={!!html && props.available === true} else={<Empty title={props.available === null ? "正在检查网页容器" : "当前环境无法显示受限网页"} description="可切换源码查看；源码预览不代表网页已渲染。" />}>
      <WebView testID="library-safe-html" html={html} allowNavigation={[]} javaScriptEnabled={false} incognito zoomable
        desktop={{ allowsBackForwardNavigationGestures: false }} class="flex-1 min-h-48 overflow-hidden rounded-md border border-border"
        onLoadStart={() => { if (lease.accepts()) loaded.set(false); }}
        onLoad={() => { if (lease.accepts()) loaded.set(true); }}
        onError={() => { if (lease.accepts()) { error.set("网页载入被拒绝或失败；未放宽安全限制。"); loaded.set(false); } }} />
    </If>}>
      <ArtifactSurface document={{ html: document.html, interactive: false, height: props.height }} testID="library-safe-html" class="flex-1 min-h-48 overflow-hidden rounded-md border border-border"
        onLoaded={() => { if (lease.accepts()) loaded.set(true); }}
        onFailed={event => { if (lease.accepts()) { error.set(event.message); loaded.set(false); } }} />
    </If>
  </View>;
}

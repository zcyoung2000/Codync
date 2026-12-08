import { cleanup, nativeComponent, signal, Text, View } from "nsh";
import { ArtifactContainer } from "codync-artifact-view";
import { Badge, Empty } from "../../ui/Content";
import type { Document } from "./io";
import { DocumentLease } from "./safe-html";

export const ArtifactSurface = nativeComponent<{ document: { html: string; interactive: boolean; height?: number } }, { loaded: {}; failed: { message: string }; probe: unknown }>("codync.artifact", {
  props: ["document"], events: ["loaded", "failed", "probe"],
});

export function IsolatedHTMLPreview(props: { document: Document; current: () => Document | null }) {
  const document = props.document;
  const lease = new DocumentLease(document, props.current);
  const loaded = signal(false);
  const error = signal("");
  cleanup(() => lease.dispose());
  return <View class="flex-1 min-h-0 gap-2">
    <Badge text={loaded() ? "交互网页已载入" : "正在载入交互网页"} />
    <If when={error()}><Text role="alert" class="text-sm text-destructive">{error()}</Text></If>
    <If when={ArtifactContainer.available()} else={<Empty title="此平台尚未提供隔离交互网页" description="可使用静态网页或源码视图。" />}>
      <ArtifactSurface document={{ html: document.html, interactive: true }} testID="library-interactive-html" class="flex-1 min-h-48 overflow-hidden rounded-md"
        onLoaded={() => { if (lease.accepts()) loaded.set(true); }}
        onFailed={event => { if (lease.accepts()) { loaded.set(false); error.set(event.message); } }} />
    </If>
  </View>;
}

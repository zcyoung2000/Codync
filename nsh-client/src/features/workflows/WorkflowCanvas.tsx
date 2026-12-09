import { Canvas, cleanup, createAnimatedValue, effect, signal, Text, token, untracked, View, type GestureResponderEvent, type KeyEvent, type ViewRef } from "nsh";
import { array, number, object, string, type JsonObject } from "../contracts";
import { Button } from "../../ui/Button";
import { Badge, Card } from "../../ui/Content";
import { fitCamera, MAX_SCALE, MIN_SCALE, nodeDragDelta, wheelCamera, worldPoint, zoomAt, ZOOM_STEP, type Camera, type Point, type Size } from "./camera";
import { workflowNodeSize, workflowNodeWidth } from "./node-size";
import { isWorkflowDrawingTool, WorkflowInkGesture } from "./drawing";
import { connectWorkflowNodes, workflowNodeTitle } from "./graph";
import { chooseWorkflowNodes, deleteWorkflowNodes, duplicateWorkflowNodes, marqueeWorkflowNodes, moveWorkflowNodes, WorkflowCollectionMove } from "./collection";
import { isWorkflowAnnotation, WorkflowAnnotation } from "./WorkflowAnnotation";
import { WorkflowLinkGesture, workflowConnectionAnchor, workflowConnectionHasInput, workflowConnectionOutputs, workflowInputAt } from "./connections";
import { WorkflowMinimap } from "./WorkflowMinimap";

export function WorkflowCanvas(props: {
  workflowId: string;
  ready: boolean;
  graph: JsonObject;
  editable: boolean;
  selectedNode: string | null;
  selectedNodes?: string[];
  onSelect: (id: string) => void;
  onSelection?: (ids: string[]) => void;
  onMove: (id: string, delta: Point) => void;
  onDraw?: (graph: JsonObject) => void;
  onHistory?: (direction: "undo" | "redo") => void;
  onRun?: () => void;
  onCameraChange?: (camera: Camera, viewport: Size) => void;
}) {
  type LinkGesture = { ticket: WorkflowLinkGesture; pointer: Point; startPage: Point; startWorld: Point };
  const camera = signal<Camera>({ x: 40, y: 40, scale: 1 });
  const cameraX = createAnimatedValue(40);
  const cameraY = createAnimatedValue(40);
  const viewport = signal({ width: 0, height: 0 });
  const tool = signal("pan");
  const panning = signal(false);
  const inkBusy = signal(false);
  const inkPreview = signal<JsonObject | null>(null);
  const inkError = signal("");
  const measured = signal(0);
  const marqueeRect = signal<{ x: number; y: number; width: number; height: number } | null>(null);
  const linkGesture = signal<LinkGesture | null>(null);
  const showMinimap = signal(false);
  const heights = new Map<string, number>();
  const nodes = () => array(props.graph.nodes).map(object);
  let identity = "";
  let fitted = false;
  let fitTimer: ReturnType<typeof setTimeout> | undefined;
  let panStart: { workflowId: string; camera: Camera } | null = null;
  let nodeDrag: { workflowId: string; id: string; scale: number; node: JsonObject; move?: WorkflowCollectionMove } | null = null;
  let dragShift = false;
  let canvasRef: ViewRef | undefined;
  let marquee: { workflowId: string; graph: JsonObject; camera: Camera; from: Point; base: string[]; pointer: number } | null = null;
  const selection = () => props.selectedNodes ?? (props.selectedNode ? [props.selectedNode] : []);
  const select = (ids: string[]) => { if (props.onSelection) props.onSelection(ids); else if (ids.length === 1) props.onSelect(ids[0]); };
  const choose = (id: string, extend: boolean) => { const ids = chooseWorkflowNodes(selection(), id, extend); select(ids); canvasRef?.focus(); return ids; };
  const cancelMarquee = () => { marquee = null; marqueeRect.set(null); };
  const collectionEditable = () => props.ready && props.editable && !!props.onDraw;
  const cancelLink = () => { linkGesture()?.ticket.cancel(); linkGesture.set(null); };
  const linkValid = (ticket: WorkflowLinkGesture) => linkGesture()?.ticket === ticket && ticket.matches(props.workflowId, props.graph, props.ready && props.editable && !!props.onDraw, tool());
  const collectionEdit = (action: "duplicate" | "delete" | Point) => {
    if (!collectionEditable() || panning() || inkBusy() || nodeDrag || marquee || linkGesture()) return;
    try {
      if (action === "duplicate") { const next = duplicateWorkflowNodes(props.graph, selection()); if (next.graph !== props.graph) { props.onDraw?.(next.graph); select(next.ids); } }
      else if (action === "delete") { const next = deleteWorkflowNodes(props.graph, selection()); if (next !== props.graph) { props.onDraw?.(next); select(selection().filter(id => array(next.nodes).some(node => object(node).id === id))); } }
      else { const next = moveWorkflowNodes(props.graph, selection(), action); if (next !== props.graph) props.onDraw?.(next); }
      canvasRef?.focus();
    } catch (error) { inkError.set(error instanceof Error ? error.message : String(error)); }
  };
  const collectionKey = (event: KeyEvent) => {
    if (!event.defaultPrevented || !collectionEditable() || event.modifiers.alt || panning() || inkBusy() || nodeDrag || marquee || linkGesture()) return;
    const command = event.modifiers.platform || event.modifiers.control;
    if (command && event.key.toLowerCase() === "z") props.onHistory?.(event.modifiers.shift ? "redo" : "undo");
    else if (command && (event.key === "=" || event.key === "+")) zoom(1);
    else if (command && event.key === "-") zoom(-1);
    else if (command && event.key === "0") zoom(0);
    else if (command && event.key === "Enter") props.onRun?.();
    else if (!command && event.modifiers.shift && event.key === "1") fit();
    else if (command && event.key.toLowerCase() === "a") select(nodes().filter(node => node.locked !== true).map(node => string(node.id)));
    else if (command && event.key.toLowerCase() === "d") collectionEdit("duplicate");
    else if (!command && ["Delete", "Backspace"].includes(event.key)) collectionEdit("delete");
    else if (!command && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) {
      const step = event.modifiers.shift ? 32 : 8;
      collectionEdit({ x: event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0, y: event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0 });
    }
  };
  const beginLink = (node: JsonObject, branch: string, event: GestureResponderEvent) => {
    if (!props.ready || !props.editable || !props.onDraw || event.touches.length !== 1 || panning() || inkBusy() || nodeDrag || marquee) return false;
    cancelLink();
    fitted = true;
    const ticket = new WorkflowLinkGesture(props.workflowId, props.graph, string(node.id), branch, event.identifier, camera(), tool());
    const anchor = workflowConnectionAnchor(node, branch || null, "output", heights.get(string(node.id)));
    const pointer = { x: event.pageX, y: event.pageY };
    const gesture: LinkGesture = { ticket, pointer, startPage: pointer, startWorld: { x: anchor.x + event.locationX - 10, y: anchor.y + event.locationY - 10 } };
    linkGesture.set(gesture);
    return true;
  };
  const moveLink = (event: GestureResponderEvent) => {
    const current = linkGesture();
    if (!current || current.ticket.pointer !== event.identifier) return;
    if (event.touches.length > 1 || !linkValid(current.ticket)) { cancelLink(); return; }
    linkGesture.set({ ...current, pointer: { x: event.pageX, y: event.pageY } });
  };
  const finishLink = (event: GestureResponderEvent) => {
    const current = linkGesture();
    if (!current || current.ticket.pointer !== event.identifier) return;
    if (event.touches.length > 1 || event.changedTouches.length > 1 || !linkValid(current.ticket)) { cancelLink(); return; }
    if (!current.ticket.release(event.identifier)) return;
    const ticket = current.ticket;
    const point = { x: current.startWorld.x + (event.pageX - current.startPage.x) / ticket.camera.scale, y: current.startWorld.y + (event.pageY - current.startPage.y) / ticket.camera.scale };
    const destination = workflowInputAt(ticket.graph, point, ticket.camera.scale, heights);
    cancelLink();
    if (!destination) { inkError.set("请将连线拖至合法的输入端口；工作流未修改。"); return; }
    try { props.onDraw?.(connectWorkflowNodes(ticket.graph, ticket.from, destination, ticket.branch || null)); inkError.set(""); }
    catch (error) { inkError.set(error instanceof Error ? error.message : "此起点与终点不能连接。"); }
  };
  const startMarquee = (event: GestureResponderEvent) => {
    if (tool() !== "select" || !props.ready || event.touches.length > 1 || nodeDrag) return;
    fitted = true;
    marquee = { workflowId: props.workflowId, graph: props.graph, camera: { ...camera() }, from: { x: event.locationX, y: event.locationY }, base: event.modifiers.shift ? [...selection()] : [], pointer: event.identifier };
    marqueeRect.set({ x: event.locationX, y: event.locationY, width: 0, height: 0 });
    canvasRef?.focus();
    return true;
  };
  const moveMarquee = (event: GestureResponderEvent) => {
    if (!marquee || event.identifier !== marquee.pointer) return;
    if (marquee.workflowId !== props.workflowId || marquee.graph !== props.graph || tool() !== "select" || event.touches.length > 1) { cancelMarquee(); return; }
    marqueeRect.set({ x: Math.min(marquee.from.x, event.locationX), y: Math.min(marquee.from.y, event.locationY), width: Math.abs(event.locationX - marquee.from.x), height: Math.abs(event.locationY - marquee.from.y) });
  };
  const endMarquee = (event: GestureResponderEvent) => {
    moveMarquee(event);
    const start = marquee;
    if (!start || event.identifier !== start.pointer) return;
    const boxes = nodes().map(node => ({ id: string(node.id), x: number(object(node.at).x), y: number(object(node.at).y), width: workflowNodeWidth(node), height: heights.get(string(node.id)) ?? number(workflowNodeSize(node, workflowNodeWidth(node)).height) }));
    const picked = marqueeWorkflowNodes(start.graph, boxes, worldPoint(start.camera, start.from), worldPoint(start.camera, { x: event.locationX, y: event.locationY }), start.base);
    cancelMarquee(); select(picked);
  };
  let ink: WorkflowInkGesture | null = null;
  let inkPointer: number | null = null;
  const cancelInk = () => { ink?.cancel(); ink = null; inkPointer = null; inkPreview.set(null); inkBusy.set(false); };
  const canDraw = () => props.ready && props.editable && !!props.onDraw && isWorkflowDrawingTool(tool());
  const startInk = (event: GestureResponderEvent) => {
    const mode = tool();
    if (!canDraw() || !isWorkflowDrawingTool(mode) || event.touches.length > 1 || panning() || nodeDrag) return;
    cancelInk();
    fitted = true;
    inkError.set("");
    ink = new WorkflowInkGesture(props.workflowId, props.graph, mode, camera(), { x: event.locationX, y: event.locationY }, token("foreground"));
    inkPointer = event.identifier;
    inkBusy.set(true);
    inkPreview.set(ink.preview());
    if (ink.error()) { inkError.set(ink.error()!); cancelInk(); }
    return true;
  };
  const moveInk = (event: GestureResponderEvent) => {
    if (!ink || inkPointer !== event.identifier) return;
    if (event.touches.length > 1 || !ink.matches(props.workflowId, props.graph, canDraw(), tool())) { cancelInk(); return; }
    for (const sample of [...event.coalesced, event]) ink.sample({ x: sample.locationX, y: sample.locationY });
    inkPreview.set(ink.preview());
    if (ink.error()) { inkError.set(ink.error()!); cancelInk(); }
  };
  const endInk = (event: GestureResponderEvent) => {
    moveInk(event);
    const current = ink;
    if (!current || inkPointer !== event.identifier) return;
    const next = current.finish(props.workflowId, props.graph, canDraw(), tool());
    if (current.error()) inkError.set(current.error()!);
    cancelInk();
    if (next) props.onDraw?.(next);
  };
  const apply = (next: Camera) => {
    cameraX.set(next.x);
    cameraY.set(next.y);
    camera.set(next);
  };
  const fit = () => {
    if (panning() || inkBusy() || nodeDrag || marquee || linkGesture() || viewport().width < 2 || viewport().height < 2) return;
    fitted = true;
    apply(fitCamera(nodes().map(node => ({
      x: number(object(node.at).x), y: number(object(node.at).y), width: workflowNodeWidth(node),
      height: heights.get(string(node.id)) ?? number(workflowNodeSize(node, workflowNodeWidth(node)).height),
    })), viewport()));
  };
  effect(() => {
    const workflowId = props.workflowId;
    const ready = props.ready;
    const size = viewport();
    nodes(); measured();
    untracked(() => {
      if (identity !== workflowId) {
        identity = workflowId;
        fitted = false;
        panStart = null;
        nodeDrag = null;
        cancelMarquee();
        cancelLink();
        cancelInk();
        inkError.set("");
        panning.set(false);
        tool.set("pan");
        heights.clear();
        apply({ x: 40, y: 40, scale: 1 });
      }
      if (fitTimer !== undefined) clearTimeout(fitTimer);
      fitTimer = undefined;
      if (ready && size.width >= 2 && size.height >= 2 && !fitted) {
        fitTimer = setTimeout(() => { fitTimer = undefined; if (identity === workflowId && !fitted) fit(); }, 200);
      }
    });
  });
  cleanup(() => { if (fitTimer !== undefined) clearTimeout(fitTimer); cancelInk(); cancelMarquee(); cancelLink(); });
  effect(() => props.onCameraChange?.(camera(), viewport()));
  effect(() => {
    const editable = props.editable;
    const ready = props.ready;
    const mode = tool();
    const current = nodes();
    if (nodeDrag && (!editable || mode !== "select" || !current.some(node => node === nodeDrag?.node))) nodeDrag = null;
    if (linkGesture() && !linkValid(linkGesture()!.ticket)) cancelLink();
    const graph = props.graph;
    if (ink && !ink.matches(props.workflowId, graph, editable && ready && !!props.onDraw, mode)) cancelInk();
    if (marquee && (marquee.workflowId !== props.workflowId || marquee.graph !== graph || mode !== "select" || !ready)) cancelMarquee();
  });
  const zoom = (direction: -1 | 0 | 1) => {
    if (panning() || inkBusy() || nodeDrag || marquee || linkGesture() || viewport().width < 2 || viewport().height < 2) return;
    fitted = true;
    apply(zoomAt(camera(), { x: viewport().width / 2, y: viewport().height / 2 }, direction === 0 ? 1 / camera().scale : direction > 0 ? ZOOM_STEP : 1 / ZOOM_STEP));
  };
  return <View class="flex-1 min-w-0 min-h-0">
    <View class="flex-row flex-wrap items-center gap-2 border-b border-border px-3 py-2">
      <Button label="平移画布" testID="workflow-tool-pan" selected={tool() === "pan"} disabled={panning() || inkBusy()} onPress={() => tool.set("pan")} />
      <Button label="选择与移动" testID="workflow-tool-select" selected={tool() === "select"} disabled={panning() || inkBusy()} onPress={() => tool.set("select")} />
      <Each of={[{ id: "pen", label: "画笔" }, { id: "marker", label: "荧光笔" }, { id: "eraser", label: "橡皮擦" }]} key={mode => mode.id}>{mode => <Button label={mode().label} testID={`workflow-tool-${mode().id}`} selected={tool() === mode().id} disabled={panning() || inkBusy() || !props.ready || !props.editable || !props.onDraw} onPress={() => tool.set(mode().id)} />}</Each>
      <Button label="缩小画布" testID="workflow-zoom-out" disabled={panning() || inkBusy() || camera().scale <= MIN_SCALE} onPress={() => zoom(-1)} />
      <Button label={`${Math.round(camera().scale * 100)}%`} testID="workflow-actual-size" disabled={panning() || inkBusy()} onPress={() => zoom(0)} />
      <Button label="放大画布" testID="workflow-zoom-in" disabled={panning() || inkBusy() || camera().scale >= MAX_SCALE} onPress={() => zoom(1)} />
      <Button label="适配画布" testID="workflow-fit" disabled={panning() || inkBusy() || !props.ready} onPress={fit} />
      <Button label="小地图" testID="workflow-toggle-minimap" selected={showMinimap()} disabled={!props.ready || !nodes().length} onPress={() => showMinimap.update(value => !value)} />
    </View>
    <If when={props.onSelection}><View class="flex-row flex-wrap items-center gap-2 border-b border-border px-3 py-2">
      <Text testID="workflow-selection-count" class="text-xs text-muted-foreground">{`已选 ${selection().length} 个节点`}</Text>
      <Button label="全选节点" testID="workflow-select-all" disabled={!props.ready || panning() || inkBusy()} onPress={() => { select(nodes().filter(node => node.locked !== true).map(node => string(node.id))); canvasRef?.focus(); }} />
      <Button label="清除选择" testID="workflow-clear-selection" disabled={!selection().length || panning() || inkBusy()} onPress={() => select([])} />
      <Button label="创建所选副本" testID="workflow-duplicate-selection" disabled={!collectionEditable() || !selection().length || panning() || inkBusy()} onPress={() => collectionEdit("duplicate")} />
      <Button label="删除所选节点" testID="workflow-delete-selection" disabled={!collectionEditable() || !nodes().some(node => selection().includes(string(node.id)) && node.locked !== true) || panning() || inkBusy()} onPress={() => collectionEdit("delete")} />
    </View></If>
    <If when={inkError()}><Text testID="workflow-drawing-error" role="alert" class="px-3 py-2 text-sm text-destructive">{inkError()}</Text></If>
    <View testID="workflow-canvas-viewport" accessibilityLabel="工作流画布" class="flex-1 min-w-0 min-h-0 overflow-hidden bg-muted" ref={value => { canvasRef = value; }} focusable
      captureKeys={collectionEditable() ? ["mod+z", "mod+shift+z", "mod+=", "mod+-", "mod+0", "mod+enter", "shift+1", "mod+a", "mod+d", "delete", "backspace", "left", "right", "up", "down", "shift+left", "shift+right", "shift+up", "shift+down"] : []} onKeyDown={collectionKey}
      onLayout={({ bounds }) => {
        const next = bounds.size;
        if (next.width !== viewport().width || next.height !== viewport().height) { cancelLink(); viewport.set({ width: next.width, height: next.height }); }
      }}
      pan={tool() === "pan" ? { x: cameraX, y: cameraY } : undefined}
      onPanStart={tool() === "pan" ? () => { if (linkGesture()) return; fitted = true; panStart = { workflowId: props.workflowId, camera: camera() }; panning.set(true); } : undefined}
      onPanEnd={tool() === "pan" ? event => {
        const start = panStart; panStart = null; panning.set(false);
        if (!start || start.workflowId !== props.workflowId) return;
        apply(event.cancelled ? start.camera : { ...start.camera, x: event.value?.x ?? start.camera.x + event.translation.x, y: event.value?.y ?? start.camera.y + event.translation.y });
      } : undefined}
      onWheel={event => {
        if (panning() || inkBusy() || nodeDrag || marquee || linkGesture()) return;
        fitted = true;
        apply(wheelCamera(camera(), { delta: event.delta, deltaMode: event.deltaMode, control: event.modifiers.control, platform: event.modifiers.platform }, event.position));
      }}
      onPinch={event => {
        if (panning() || inkBusy() || nodeDrag || marquee || linkGesture()) return;
        fitted = true;
        apply(zoomAt(camera(), event.position, 1 + event.delta));
      }}>
      <If when={tool() === "select" && props.ready && props.onSelection}><View testID="workflow-selection-surface" class="absolute inset-0"
        onStartShouldSetResponder={() => tool() === "select" && props.ready}
        onResponderGrant={startMarquee} onResponderMove={moveMarquee} onResponderRelease={endMarquee}
        onResponderStart={event => { if (event.touches.length > 1) cancelMarquee(); }} onResponderTerminate={cancelMarquee} onResponderTerminationRequest={() => false} /></If>
      <Canvas class="absolute inset-0" style={{ pointerEvents: "none" }} draw={context => {
        measured();
        const scale = camera().scale;
        context.lineCap = "round"; context.lineJoin = "round";
        for (const raw of array((inkPreview() ?? props.graph).strokes)) {
          const stroke = object(raw); const points = array(stroke.points).map(object);
          if (!points.length || !["pen", "marker"].includes(string(stroke.brush)) || !Number.isFinite(Number(stroke.width))) continue;
          context.strokeStyle = string(stroke.color, "#1c1c1e"); context.lineWidth = number(stroke.width) * scale;
          context.beginPath();
          points.forEach((point, index) => {
            const horizontal = cameraX.add(number(point.x) * scale); const vertical = cameraY.add(number(point.y) * scale);
            if (index === 0) context.moveTo(horizontal, vertical); else context.lineTo(horizontal, vertical);
          });
          context.stroke();
        }
        context.strokeStyle = token("border"); context.lineWidth = 2 * camera().scale;
        for (const edge of array(props.graph.edges).map(object)) {
          const from = nodes().find(node => node.id === edge.from); const to = nodes().find(node => node.id === edge.to);
          if (!from || !to) continue;
          const start = workflowConnectionAnchor(from, string(edge.branch) || null, "output", heights.get(string(from.id)));
          const end = workflowConnectionAnchor(to, null, "input", heights.get(string(to.id)));
          const scale = camera().scale;
          context.beginPath(); context.moveTo(cameraX.add(start.x * scale), cameraY.add(start.y * scale));
          context.bezierCurveTo(cameraX.add((start.x + 64) * scale), cameraY.add(start.y * scale), cameraX.add((end.x - 64) * scale), cameraY.add(end.y * scale), cameraX.add(end.x * scale), cameraY.add(end.y * scale)); context.stroke();
        }
        const pending = linkGesture();
        const source = pending && nodes().find(node => node.id === pending.ticket.from);
        if (pending && source) {
          const start = workflowConnectionAnchor(source, pending.ticket.branch || null, "output", heights.get(string(source.id)));
          const pointer = { x: pending.startWorld.x + (pending.pointer.x - pending.startPage.x) / pending.ticket.camera.scale, y: pending.startWorld.y + (pending.pointer.y - pending.startPage.y) / pending.ticket.camera.scale };
          context.strokeStyle = token("primary"); context.lineWidth = 2; context.setLineDash([6, 4]); context.beginPath();
          context.moveTo(cameraX.add(start.x * scale), cameraY.add(start.y * scale));
          context.bezierCurveTo(cameraX.add((start.x + 48) * scale), cameraY.add(start.y * scale), cameraX.add((pointer.x - 48) * scale), cameraY.add(pointer.y * scale), cameraX.add(pointer.x * scale), cameraY.add(pointer.y * scale)); context.stroke(); context.setLineDash([]);
        }
      }} />
      <View style={{ position: "absolute", left: 0, top: 0, width: viewport().width, height: viewport().height, pointerEvents: "box-none", transformOrigin: "top left", transform: [{ translateX: cameraX }, { translateY: cameraY }, { scale: camera().scale }] }}>
        <Each of={nodes()} key={node => string(node.id)}>{node => <View testID={`workflow-canvas-node-${string(node().id)}`}
          accessibilityLabel={`选择 ${workflowNodeTitle(node())}`} role="button"
          style={{ position: "absolute", left: number(object(node().at).x), top: number(object(node().at).y), width: workflowNodeWidth(node()), borderWidth: 2, borderRadius: 12, borderColor: selection().includes(string(node().id)) ? token("primary") : "transparent" }}
          onTouchStart={event => { dragShift = event.modifiers.shift; }}
          onPress={event => { if (tool() === "select") choose(string(node().id), event.modifiers.shift); }}
          onLayout={({ bounds }) => {
            const id = string(node().id);
            if (heights.get(id) !== bounds.size.height) { heights.set(id, bounds.size.height); measured.update(value => value + 1); }
          }}
          onPanStart={tool() === "select" && props.editable ? () => {
            const ids = choose(string(node().id), dragShift); fitted = true;
            nodeDrag = { workflowId: props.workflowId, id: string(node().id), scale: camera().scale, node: node(), move: props.onDraw && props.onSelection ? new WorkflowCollectionMove(props.workflowId, props.graph, ids, camera().scale) : undefined };
          } : undefined}
          onPanEnd={tool() === "select" && props.editable ? event => {
            const start = nodeDrag; nodeDrag = null;
            if (!start || event.cancelled || start.workflowId !== props.workflowId || start.id !== node().id || start.node !== node() || !props.editable) return;
            try {
              if (start.move) { const next = start.move.finish(props.workflowId, props.graph, selection(), collectionEditable(), event.translation); if (next && next !== props.graph) props.onDraw?.(next); }
              else if (node().locked !== true) props.onMove(start.id, nodeDragDelta(event.translation, start.scale));
            } catch (error) { inkError.set(error instanceof Error ? error.message : String(error)); }
          } : undefined}>
          <If when={isWorkflowAnnotation(node().kind)}><WorkflowAnnotation node={node()} /></If>
          <If when={!isWorkflowAnnotation(node().kind)}>
          <Card title={workflowNodeTitle(node())}>
            <Badge text={string(node().kind)} />
            <Text class="text-sm text-muted-foreground line-clamp-3">{string(object(node().fields).text ?? object(node().fields).task ?? object(node().fields).question)}</Text>
            <Button label={`编辑 ${workflowNodeTitle(node())}`} testID={`workflow-canvas-edit-${string(node().id)}`} selected={props.selectedNode === node().id} onPress={() => props.onSelect(string(node().id))} />
          </Card>
          </If>
          <Each of={workflowConnectionOutputs(node())} key={branch => branch || "default"}>{branch => {
            return <View testID={`workflow-connection-output-${string(node().id)}-${branch() || "default"}`} accessibilityLabel={`从 ${workflowNodeTitle(node())}${branch() ? ` · ${branch()}` : ""} 拖动连线`} role="button" class="size-5 rounded-full border-2 border-primary bg-background shadow-sm"
              style={{ position: "absolute", left: "100%", marginLeft: 4, top: node().kind === "condition" ? branch() === "yes" ? "32%" : "72%" : "50%", marginTop: -10 }}
              disabled={!props.ready || !props.editable || !props.onDraw}
              onStartShouldSetResponder={event => event.touches.length === 1 && props.ready && props.editable && !!props.onDraw}
              onResponderGrant={event => beginLink(node(), branch(), event)} onResponderMove={moveLink} onResponderRelease={finishLink} onResponderStart={event => { if (event.touches.length > 1) cancelLink(); }} onResponderTerminate={cancelLink} onResponderTerminationRequest={() => false}>
                <Text style={{ pointerEvents: "none" }} class="text-center text-[10px] text-primary">{branch() === "yes" ? "Y" : branch() === "no" ? "N" : "→"}</Text>
              </View>;
          }}</Each>
          <If when={workflowConnectionHasInput(node())}><View testID={`workflow-connection-input-${string(node().id)}`} accessibilityLabel={`连接到 ${workflowNodeTitle(node())} 输入端口`} role="button" class="size-5 rounded-full border-2 border-primary bg-background shadow-sm"
            style={{ position: "absolute", left: -24, top: "50%", marginTop: -10, pointerEvents: "none" }} /></If>
        </View>}</Each>
      </View>
      <If when={showMinimap() && props.ready && nodes().length}><WorkflowMinimap graph={props.graph} camera={camera()} viewport={viewport()} heights={(measured(), new Map(heights))} disabled={panning() || inkBusy() || !!nodeDrag || !!marquee || !!linkGesture()} onJump={next => { fitted = true; apply(next); }} /></If>
      <If when={marqueeRect()}><View testID="workflow-selection-rectangle" style={{ position: "absolute", left: marqueeRect()!.x, top: marqueeRect()!.y, width: marqueeRect()!.width, height: marqueeRect()!.height, pointerEvents: "none", borderWidth: 1, borderColor: token("primary"), backgroundColor: token("primary"), opacity: 0.2 }} /></If>
      <If when={canDraw()}><View testID="workflow-ink-surface" accessibilityLabel="工作流绘图区域" class="absolute inset-0"
        onStartShouldSetResponder={() => canDraw()}
        onResponderGrant={startInk}
        onResponderMove={moveInk}
        onResponderRelease={endInk}
        onResponderStart={event => { if (event.touches.length > 1) cancelInk(); }}
        onResponderTerminate={cancelInk}
        onResponderTerminationRequest={() => false} /></If>
    </View>
  </View>;
}

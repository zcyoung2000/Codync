import { effect, List, Scroll, signal, Text, untracked, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { array, number, object, string, type FeatureClient, type JsonObject } from "../contracts";
import { createMutation, createRead } from "../requests";
import { Button } from "../../ui/Button";
import { Badge, Card, Empty } from "../../ui/Content";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { Tabs } from "../../ui/Tabs";
import { WorkflowFields } from "./WorkflowFields";
import { GraphHistory } from "./history";
import { normalizeWorkflowNodeWidth, workflowNodeSize, workflowNodeWidth, workflowNodeWidthBounds } from "./node-size";
import { WorkflowRuns } from "./WorkflowRuns";
import { WorkflowCanvas } from "./WorkflowCanvas";
import { cloneWorkflowGraphWithNewIds, connectWorkflowNodes, copyWorkflowTitle, makeWorkflowNode, WORKFLOW_NODE_KINDS, workflowConnectionProblem, workflowGraphProblem, workflowNodeTitle } from "./graph";
import { localWorkflowPins, type WorkflowPinStore } from "./pins";
import type { Camera, Size } from "./camera";

export function WorkflowsPage(props: { client: FeatureClient; pins?: WorkflowPinStore; initialWorkflowId?: string | null; onCameraChange?: (camera: Camera, viewport: Size) => void }) {
  const pins = props.pins ?? localWorkflowPins();
  const listing = createRead(props.client, "workflows", () => ({}));
  const selected = signal<string | null>(props.initialWorkflowId ?? null);
  const details = createRead(props.client, "workflow", () => selected() ? { id: selected(), reveal: false } : null);
  const versions = createRead(props.client, "workflowVersions", () => selected() ? { id: selected() } : null);
  const startedRun = signal<{ workflowId: string; runId: string } | null>(null);
  const drafts = signal<Record<string, { graph: JsonObject; script: string; baseRevision: number; dirty: boolean }>>({});
  const graph = () => drafts()[selected() ?? ""]?.graph ?? { nodes: [], edges: [], strokes: [] };
  const mutation = createMutation(props.client);
  const view = signal("canvas");
  const selectedNode = signal<string | null>(null);
  const selectedNodes = signal<string[]>([]);
  const nodeWidthDraft = signal("");
  const newKind = signal("prompt");
  const newTitle = signal("");
  const edgeFrom = signal<string | null>(null);
  const edgeTo = signal<string | null>(null);
  const branch = signal<string | null>(null);
  const notice = signal("");
  const previewVersion = signal<JsonObject | null>(null);
  const histories = new Map<string, GraphHistory>();
  const historyRevision = signal(0);
  const search = signal("");
  const history = () => { historyRevision(); const id = selected(); return id ? histories.get(id) : undefined; };
  const workflow = () => object(object(details.value()).workflow);
  const summaries = () => array(object(listing.value()).workflows).map(object);
  const pinnedRows = () => pins.ids().flatMap(id => { const row = summaries().find(row => row.id === id); return row ? [row] : []; });
  const isPinned = () => !!selected() && pins.ids().includes(selected()!);
  const chooseWorkflow = (id: string) => { selected.set(id); selectedNodes.set([]); selectedNode.set(null); nodeWidthDraft.set(""); previewVersion.set(null); };
  effect(() => {
    const id = props.initialWorkflowId;
    untracked(() => { if (id && selected() !== id) chooseWorkflow(id); });
  });
  const togglePin = () => { const id = selected(); if (id && pins.ready() && !pins.busy()) void pins.update(id, !isPinned()).catch(() => {}); };
  const readOnly = () => !!previewVersion() || workflow().editMode === "readOnly";
  const graphEditable = () => !readOnly() && !details.loading() && workflow().id === selected() && workflow().source !== "script";
  const graphProblem = () => workflowGraphProblem(graph());
  effect(() => {
    const result = object(object(details.value()).workflow);
    const id = string(result.id);
    if (!id) return;
    untracked(() => {
      if (!drafts()[id]?.dirty) { histories.get(id)?.clear(); historyRevision.update(value => value + 1); }
      drafts.update(current => current[id]?.dirty ? current : { ...current, [id]: { graph: object(result.graph), script: string(result.script), baseRevision: number(result.revision), dirty: false } });
    });
  });
  const editGraph = (next: JsonObject, record = true) => {
    const id = selected(); if (!id || !graphEditable() || mutation.blocked()) return;
    if (next === graph() || JSON.stringify(next) === JSON.stringify(graph())) return;
    if (record) { const saved = histories.get(id) ?? new GraphHistory(); saved.record(graph(), next); histories.set(id, saved); historyRevision.update(value => value + 1); }
    drafts.update(current => ({ ...current, [id]: { ...current[id], graph: next, script: current[id]?.script ?? "", baseRevision: current[id]?.baseRevision ?? 0, dirty: true } }));
  };
  const travel = (direction: "undo" | "redo") => {
    if (!graphEditable() || mutation.blocked()) return;
    const next = history()?.[direction](graph());
    if (next) { editGraph(next, false); historyRevision.update(value => value + 1); }
  };
  const nodes = () => array(graph().nodes).map(object);
  const node = () => array((previewVersion() ?? graph()).nodes).map(object).find(value => value.id === selectedNode()) ?? {};
  let observedWidth = "";
  effect(() => {
    const current = node();
    const identity = JSON.stringify([selected(), current.id, current.kind, workflowNodeWidth(current)]);
    if (identity !== observedWidth) {
      observedWidth = identity;
      untracked(() => nodeWidthDraft.set(current.id ? String(workflowNodeWidth(current)) : ""));
    }
  });
  const selectNodes = (ids: string[]) => {
    const shown = array((previewVersion() ?? graph()).nodes).map(object);
    const current = [...new Set(ids)].filter(id => shown.some(node => node.id === id));
    selectedNodes.set(current);
    const id = current.length === 1 ? current[0] : null;
    selectedNode.set(id);
    nodeWidthDraft.set(id ? String(workflowNodeWidth(shown.find(node => node.id === id)!)) : "");
  };
  const selectNode = (id: string) => selectNodes([id]);
  effect(() => {
    const current = selectedNodes(); const shown = array((previewVersion() ?? graph()).nodes).map(object);
    const valid = current.filter(id => shown.some(node => node.id === id));
    if (valid.length !== current.length) untracked(() => selectNodes(valid));
  });
  const applyNodeWidth = () => {
    const selected = node();
    const id = string(selected.id);
    const width = normalizeWorkflowNodeWidth(string(selected.kind), nodeWidthDraft());
    if (!id || width === null || !graphEditable() || selected.locked === true) return;
    editGraph({ ...graph(), nodes: nodes().map(value => value.id === id ? { ...value, size: workflowNodeSize(value, width) } : value) });
    nodeWidthDraft.set(String(width));
  };
  const changeNode = (changes: JsonObject) => {
    if (node().locked === true && changes.locked === undefined) return;
    editGraph({ ...graph(), nodes: nodes().map(value => value.id === selectedNode() ? { ...value, ...changes } : value) });
  };
  const save = async () => {
    const id = selected(); const draft = drafts()[id ?? ""]; if (!id || !draft || readOnly()) return false;
    if (workflow().source !== "script" && graphProblem()) { notice.set(graphProblem()!); return false; }
    const result = await mutation.run(workflow().source === "script" ? "saveWorkflowScript" : "saveWorkflowGraph", { id, baseRevision: draft.baseRevision, ...(workflow().source === "script" ? { script: draft.script } : { graph: draft.graph }) }, "保存工作流");
    if (result?.outcome !== "succeeded") return false;
    const answer = object(result.value);
    if (answer.conflict === true || answer.ok === false) { notice.set("工作流已在别处修改。当前草稿保留，请核对最新版本。"); return false; }
    const saved = object(answer.workflow);
    drafts.update(current => ({ ...current, [id]: { ...current[id], baseRevision: number(saved.revision ?? answer.revision, draft.baseRevision), dirty: current[id] !== draft } }));
    await Promise.all([details.refresh(), listing.refresh(), versions.refresh()]);
    return true;
  };
  const start = async () => {
    const id = selected(); if (!id || previewVersion()) return;
    if (workflow().source !== "script" && graphProblem()) { notice.set(graphProblem()!); return; }
    if (drafts()[id]?.dirty && !await save()) return;
    if (selected() !== id) return;
    const result = await mutation.run("startWorkflowRun", { id, requestId: crypto.randomUUID() }, "运行工作流");
    if (result?.outcome === "succeeded" && selected() === id) {
      const runId = string(object(object(result.value).run).id);
      if (runId) startedRun.set({ workflowId: id, runId });
      view.set("runs");
    }
  };
  const create = async () => {
    if (!newTitle().trim()) return;
    const result = await mutation.run("createWorkflow", { title: newTitle().trim() }, "创建工作流");
    if (result?.outcome === "succeeded") { await listing.refresh(); selected.set(string(object(object(result.value).workflow).id) || null); newTitle.set(""); }
  };
  const duplicate = async () => {
    const id = selected();
    const current = workflow();
    if (!id || current.id !== id || readOnly() || mutation.blocked()) return;
    const draft = drafts()[id];
    const graphCopy = cloneWorkflowGraphWithNewIds(draft?.graph ?? object(current.graph));
    const script = draft?.script ?? string(current.script);
    const result = await mutation.run("createWorkflow", { title: copyWorkflowTitle(string(current.title)), graph: graphCopy, ...(current.source === "script" ? { script } : {}) }, "复制工作流");
    if (result?.outcome !== "succeeded" || selected() !== id) return;
    await listing.refresh();
    const createdId = string(object(object(result.value).workflow).id);
    if (createdId) chooseWorkflow(createdId);
  };
  const remove = async () => {
    const id = selected(); if (!id) return;
    const { action } = await AlertDialog.show({ title: `删除“${string(workflow().title)}”？`, actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "delete", label: "删除工作流", role: "destructive" }] });
    if (action !== "delete" || selected() !== id) return;
    if ((await mutation.run("deleteWorkflow", { id }, "删除工作流"))?.outcome === "succeeded") { selected.set(null); await listing.refresh(); }
  };
  const addNode = () => {
    if (nodes().length >= 200) { notice.set("工作流最多 200 个节点。"); return; }
    const id = crypto.randomUUID();
    if (!graphEditable() || mutation.blocked()) return;
    editGraph({ ...graph(), nodes: [...nodes(), makeWorkflowNode(newKind(), { x: 48 + nodes().length % 3 * 260, y: 48 + Math.floor(nodes().length / 3) * 180 }, id)] });
    selectNode(id);
  };
  const connectionProblem = () => edgeFrom() && edgeTo() ? workflowConnectionProblem(graph(), edgeFrom()!, edgeTo()!, branch()) : null;
  const connect = () => {
    if (!edgeFrom() || !edgeTo() || !graphEditable() || mutation.blocked()) return;
    try { editGraph(connectWorkflowNodes(graph(), edgeFrom()!, edgeTo()!, branch())); notice.set(""); }
    catch (error) { notice.set(error instanceof Error ? error.message : "这两个节点不能连接。"); }
  };
  const shownGraph = () => previewVersion() ?? graph();
  const renderedNodes = () => array(shownGraph().nodes).map(object);
  const matches = () => search().trim() ? renderedNodes().filter(value => `${workflowNodeTitle(value)} ${string(object(value.fields).text)} ${string(object(value.fields).task)} ${string(object(value.fields).question)} ${string(value.id)}`.toLowerCase().includes(search().trim().toLowerCase())) : [];
  const preview = async (versionId: string) => {
    const id = selected(); if (!id) return;
    try {
      const answer = await props.client.read("workflowVersion", { id, versionId });
      if (selected() === id) { previewVersion.set(object(object(answer).graph)); selectNodes([]); view.set("canvas"); }
    } catch (error) { if (selected() === id) notice.set(String(error)); }
  };
  const restore = async (versionId: string) => {
    const id = selected(); if (!id) return;
    const answer = await AlertDialog.show({ title: "恢复这个工作流版本？", actions: [{ id: "cancel", label: "取消", role: "cancel" }, { id: "restore", label: "恢复" }] });
    if (answer.action !== "restore" || selected() !== id) return;
    const result = await mutation.run("restoreWorkflowVersion", { id, versionId }, "恢复工作流");
    if (result?.outcome === "succeeded" && selected() === id) { previewVersion.set(null); await details.refresh(); await versions.refresh(); }
  };
  return <View class="flex-1 flex-row">
    <View class="w-56 border-r border-border bg-card">
      <View desktop={{ windowDrag: true }} class="h-14 justify-center border-b border-border px-4"><Text role="header" class="text-base font-semibold text-foreground">Workflows</Text></View>
      <View class="gap-2 p-3"><Field label="工作流名称" value={newTitle()} onChange={newTitle.set} /><Button label="新建工作流" disabled={mutation.blocked() || !newTitle().trim()} onPress={() => void create()} /></View>
      <If when={pins.error()}><Text testID="workflow-pin-error" role="alert" class="px-3 pb-2 text-xs text-destructive">{pins.error()}</Text></If>
      <If when={pinnedRows().length}><View testID="workflow-pinned-list" class="gap-1 border-b border-border p-2">
        <Text class="px-3 text-xs text-muted-foreground">本机置顶</Text>
        <Each of={pinnedRows()} key={row => string(row.id)}>{row => <Button testID={`workflow-pinned-${string(row().id)}`} label={`置顶：${string(row().title)}`} selected={selected() === row().id} variant="ghost" onPress={() => chooseWorkflow(string(row().id))} />}</Each>
      </View></If>
      <List each={array(object(listing.value()).workflows)} class="flex-1" keyExtractor={item => string(object(item).id)} estimatedItemSize={72}
        empty={<Empty title={listing.loading() ? "正在读取…" : "还没有工作流"} />}>
        {item => <View class="px-2 py-1"><Button label={string(object(item()).title)} selected={selected() === object(item()).id} variant="ghost" onPress={() => chooseWorkflow(string(object(item()).id))} /><Text class="px-3 text-xs text-muted-foreground">{string(object(item()).running) || (object(item()).enabled ? "已启用" : "已停用")}</Text></View>}
      </List>
    </View>
    <If when={!selected()}><Empty title="选择一个工作流" description="连接触发器、Agent、审批与输出，保存后运行。" /></If>
    <If when={selected()}>
      <View class="flex-1">
        <View desktop={{ windowDrag: true }} class="min-h-14 flex-row flex-wrap items-center gap-2 border-b border-border px-4 py-2">
          <Text class="flex-1 text-base font-semibold text-foreground">{string(workflow().title, "工作流")}</Text>
          <Button testID="workflow-pin" label={isPinned() ? "取消本机置顶" : "本机置顶"} selected={isPinned()} disabled={!pins.ready() || pins.busy() || workflow().id !== selected()} busy={pins.busy()} onPress={togglePin} />
          <Switch label="启用" checked={workflow().enabled === true} disabled={mutation.blocked()} onChange={enabled => void mutation.run("setWorkflowEnabled", { id: selected(), enabled }, "更新工作流").then(() => details.refresh())} />
          <Button label="保存" disabled={mutation.blocked() || !drafts()[selected() ?? ""]?.dirty || readOnly() || workflow().source !== "script" && !!graphProblem()} onPress={() => void save()} />
          <Button label="运行" variant="primary" disabled={mutation.blocked() || !!previewVersion() || workflow().source !== "script" && !!graphProblem()} onPress={() => void start()} />
          <Button label="复制工作流" disabled={mutation.blocked() || workflow().id !== selected() || !!previewVersion()} onPress={() => void duplicate()} />
          <Button label="删除…" variant="ghost" disabled={mutation.blocked()} onPress={() => void remove()} />
        </View>
        <Tabs label="工作流视图" value={view()} onChange={view.set} items={[{ id: "canvas", title: "画布" }, { id: "script", title: "脚本" }, { id: "runs", title: "运行记录" }, { id: "versions", title: "版本" }]} />
        <If when={notice() || mutation.error() || details.error()}><Text role="alert" class="px-4 py-2 text-sm text-destructive">{notice() || mutation.error() || details.error()}</Text></If>
        <If when={workflow().id === selected() && workflow().source !== "script" && !previewVersion() && graphProblem()}><Text testID="workflow-graph-problem" role="alert" class="px-4 py-2 text-sm text-destructive">{graphProblem()}</Text></If>
        <If when={view() === "canvas"}>
          <View class="flex-row flex-wrap items-end gap-3 border-b border-border p-3"><Select label="新节点" value={newKind()} items={WORKFLOW_NODE_KINDS.map(kind => ({ value: kind, title: kind }))} onChange={value => newKind.set(value ?? "prompt")} /><Button label="添加节点" disabled={mutation.blocked() || !graphEditable()} onPress={addNode} /><Button label="撤销图编辑" disabled={!graphEditable() || mutation.blocked() || !history()?.canUndo()} onPress={() => travel("undo")} /><Button label="重做图编辑" disabled={!graphEditable() || mutation.blocked() || !history()?.canRedo()} onPress={() => travel("redo")} /><If when={previewVersion()}><Badge text="只读版本预览" /><Button label="返回当前版本" onPress={() => previewVersion.set(null)} /></If><Field label="查找节点" value={search()} onChange={search.set} /></View>
          <If when={search().trim()}><View class="flex-row flex-wrap items-center gap-2 px-3 py-2"><Text class="text-xs text-muted-foreground">{matches().length} 个匹配节点</Text><Each of={matches()} key={value => string(value.id)}>{value => <Button testID={`workflow-search-result-${string(value().id)}`} label={`定位 ${workflowNodeTitle(value())}`} selected={selectedNode() === value().id} onPress={() => selectNode(string(value().id))} />}</Each></View></If>
          <View class="flex-1 flex-row">
            <WorkflowCanvas workflowId={selected() ?? ""} ready={!details.loading() && workflow().id === selected()} graph={shownGraph()} editable={graphEditable() && !mutation.blocked()} selectedNode={selectedNode()} selectedNodes={selectedNodes()} onSelect={selectNode} onSelection={selectNodes} onDraw={editGraph} onHistory={direction => { if (selected() && workflow().id === selected()) travel(direction); }} onRun={() => { if (selected() && workflow().id === selected()) void start(); }} onCameraChange={props.onCameraChange}
              onMove={(id, delta) => editGraph({ ...graph(), nodes: nodes().map(current => current.id === id && current.locked !== true ? { ...current, at: { ...object(current.at), x: number(object(current.at).x) + delta.x, y: number(object(current.at).y) + delta.y } } : current) })} />
            <If when={selectedNode()}><Scroll testID="workflow-node-properties" class="w-64 border-l border-border" contentClass="gap-3 p-4">
              <Text role="header" class="text-sm font-semibold text-foreground">{workflowNodeTitle(node())}</Text>
              <Field label="节点宽度" value={nodeWidthDraft()} onChange={nodeWidthDraft.set} readonly={!graphEditable() || node().locked === true} testID="workflow-node-width" description={`${workflowNodeWidthBounds(string(node().kind)).min}–${workflowNodeWidthBounds(string(node().kind)).max} px，应用后点击保存。`} />
              <Button label="应用节点宽度" testID="workflow-apply-node-width" disabled={!graphEditable() || node().locked === true || normalizeWorkflowNodeWidth(string(node().kind), nodeWidthDraft()) === null} onPress={applyNodeWidth} />
              <WorkflowFields node={node()} readonly={!graphEditable() || mutation.blocked() || node().locked === true} onChange={changeNode} />
              <Switch label="锁定节点" checked={node().locked === true} disabled={!graphEditable() || mutation.blocked()} onChange={locked => changeNode({ locked })} />
              <Field label="X" value={String(number(object(node().at).x))} readonly={!graphEditable() || node().locked === true} onChange={value => changeNode({ at: { ...object(node().at), x: Number(value) || 0 } })} />
              <Field label="Y" value={String(number(object(node().at).y))} readonly={!graphEditable() || node().locked === true} onChange={value => changeNode({ at: { ...object(node().at), y: Number(value) || 0 } })} />
              <Button label="移除节点" disabled={!graphEditable() || mutation.blocked() || node().locked === true} onPress={() => { editGraph({ ...graph(), nodes: nodes().filter(value => value.id !== selectedNode()), edges: array(graph().edges).filter(value => object(value).from !== selectedNode() && object(value).to !== selectedNode()) }); selectNodes([]); }} />
              <Select label="连线起点" value={edgeFrom()} disabled={!graphEditable()} items={nodes().map(value => ({ value: string(value.id), title: `${workflowNodeTitle(value)} · ${string(value.id).slice(0, 6)}` }))} onChange={value => { edgeFrom.set(value); branch.set(null); }} />
              <Select label="连线终点" value={edgeTo()} disabled={!graphEditable()} items={nodes().map(value => ({ value: string(value.id), title: `${workflowNodeTitle(value)} · ${string(value.id).slice(0, 6)}` }))} onChange={edgeTo.set} />
              <If when={nodes().some(value => value.id === edgeFrom() && value.kind === "condition")}><Select label="条件分支" value={branch()} disabled={!graphEditable()} items={[{ value: "yes", title: "Yes" }, { value: "no", title: "No" }]} onChange={branch.set} /></If>
              <If when={connectionProblem()}><Text testID="workflow-connection-problem" role="alert" class="text-sm text-destructive">{connectionProblem()}</Text></If>
              <Button label="连接节点" testID="workflow-connect" disabled={!edgeFrom() || !edgeTo() || !!connectionProblem() || !graphEditable() || mutation.blocked()} onPress={connect} />
              <Each of={array(graph().edges)}>{edge => <Button label={`移除连线 ${string(object(edge()).id).slice(0, 6)}`} onPress={() => editGraph({ ...graph(), edges: array(graph().edges).filter(value => object(value).id !== object(edge()).id) })} />}</Each>
            </Scroll></If>
          </View>
        </If>
        <If when={view() === "script"}><Scroll class="flex-1" contentClass="p-5 gap-4"><Field label="工作流脚本" value={drafts()[selected() ?? ""]?.script ?? ""} multiline readonly={workflow().source !== "script"} onChange={script => {
          const id = selected(); if (id) drafts.update(current => ({ ...current, [id]: { ...current[id], script, dirty: true } }));
        }} description={workflow().source !== "script" ? "此工作流由图编辑器管理。" : "保存使用当前 baseRevision；冲突时保留草稿。"} /></Scroll></If>
        <If when={view() === "versions"}><List each={array(object(versions.value()).versions)} class="flex-1" contentClass="p-5 gap-3" keyExtractor={value => string(object(value).id)}>
          {version => <Card title={`版本 ${number(object(version()).revision)}`}><Text class="text-sm text-muted-foreground">{new Date(number(object(version()).createdAt)).toLocaleString()}</Text><Button label="预览" onPress={() => void preview(string(object(version()).id))} /><Button label="恢复此版本…" disabled={mutation.blocked()} onPress={() => void restore(string(object(version()).id))} /></Card>}
        </List></If>
        <If when={view() === "runs"}><WorkflowRuns client={props.client} workflowId={selected()} preferredRunId={startedRun()?.workflowId === selected() ? startedRun()?.runId : null} /></If>
      </View>
    </If>
  </View>;
}

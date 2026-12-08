# 工作流多选集合与专用注释，2026-12-08

生产 TSX WorkflowsPage 已接入多选、Shift 切换、框选、全选、集合移动／复制／删除，以及文字、便签和四种形状显示。图修改沿用原草稿、GraphHistory、保存 ID 和 baseRevision；没有新 Host API 或 Rust UI。十二个不同用例在分批验证中具备通过证据，五张真实 NSH/macOS 渲染图已由模型逐张查看。整体客户端、真实 Host 和打包仍未验收。工作保留在当前 worktree 的 `codync/nsh-tsx` 分支，无 commit／push／merge。

## 官方依据与实际实现

只读官方 Electron 基线为 `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。实际参考 [WorkflowCanvas.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowCanvas.tsx)、[edit.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/edit.ts)、[workflow.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflow.ts)、[WorkflowFields.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowFields.tsx)、[workflows.css](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflows.css) 和 [Host graph.rs](/Users/Henry/code/Codync/official-electron/host/src/workflows/graph.rs)。

官方点击已选节点保留集合，Shift 切换该节点；框选使用相交边界并跳过锁定节点，Shift 框选保留原集合。全选跳过锁定节点。集合移动和方向键按 8 点网格落点，Shift 方向键移动 32 点；锁定节点不移动、不删除。复制位移 16 点，保留原节点字段和锁定值，只复制两端都在集合内的连线并生成新身份。复制不是剪贴板粘贴，不接触已冻结的系统 clipboard。

NSH 固定 v0.8.0 commit 为 `9a8afffa70042b74600217e0862ae7e364635e61`；核对了生成的 [事件与样式声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/types.d.ts)、[Canvas 声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/index.d.ts)、[测试声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/test.d.ts)、官方 [键盘说明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/elements/keyboard.md) 与 [headless 键盘实现](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/crates/nsh-testing/src/headless/keyboard.rs)。使用原生 responder、modifiers、captureKeys、ViewRef.focus、Canvas ellipse/path 和 Text 样式，没有 DOM／React 事件猜测。

- [collection.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/collection.ts)：官方集合编辑语义、原图不可变和节点／连线／坐标／1 MiB 上限保护。集合拖动捕获 workflow、graph 对象、选择集合和起始 scale，release 只提交一次；身份、图、选择或可编辑状态改变时拒绝提交。
- [WorkflowCanvas.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowCanvas.tsx)：多选描边、选择工具、框选 overlay、集合按钮和聚焦画布快捷键。框选使用实际相机／布局换算，与节点拖动、绘图和平移互斥；不是固定窗口像素偏移。只读可以选中查看，但不能集合编辑。
- [WorkflowAnnotation.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowAnnotation.tsx)：文字读取既有 font／align／bold，字号 8–96；文字自然增高，不把已存 height 强加到文字上。便签读取 tone，形状读取 fill／shape，六种官方色值和 rectangle／ellipse／diamond／triangle；便签／形状保留固定高度。形状使用 NSH Canvas，是客户端对官方字段的显示，不声称像素复制 Electron 编辑表单。
- [WorkflowFields.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowFields.tsx) 与 [WorkflowsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowsPage.tsx)：单选打开原属性编辑器，字号／对齐／粗体写入原 fields；多选关闭单节点面板。复制／删除／拖动均走同一 editGraph／撤销／重做和 revision 保存。Unknown 保留草稿并阻止集合、历史与保存操作，不自动重发，不把 Unknown 当成功或 ACK。

## 集中验证及熔断记录

这是本轮明确授权的同一“多选集合＋注释”目标，共用三次运行预算。没有执行旧相机、笔迹边缘连续性、节点宽度、统一 check、Remote、线程、Connector/Webhook 或旧综合批次。阶段不再清理 Rust／产物，删除数为零。

[完整预检](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-preflight-complete.json) 核 31 个相对依赖；外部入口仅 nsh、nsh/base、nsh/desktop、nsh/test。[独立夹具](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-collection/nsh.json) 为 dependencies:{}，无 Rust 或实际 Session。第一次静态清单遗漏 open() 的两个 App 入口，运行测试前已补全并另存预检；旧材料保留。运行均为 CARGO_NET_OFFLINE=true，使用已有 runner，日志未触发应用 Rust 构建。

| 调用 | 实际范围与结果 |
| --- | --- |
| 1 | headless 结构／交互：6/8；两项失败为官方 oracle 在 QuickJS 无 structuredClone，以及 headless macOS 环境不分发 raw key。[原日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-structure-1.log) |
| 2 | 修正测试参考环境后 8/8，635ms。oracle 临时提供仅用于 JSON graph 的 clone shim 后立即移除；headless 改用源码明确支持 raw key 的 Linux 环境。完整八项重跑，包含六项重复执行，不冒称只跑失败项。[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-structure-2.log) |
| 3 | 真正 macOS 目标的四项新页面／集合拖动交互：4/4，23.2s；原 revision 保存、撤销／重做、专用注释和 Unknown 封锁。五张截图成功生成。[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-native-3.log) |

十二个不同用例具备通过证据；20 次用例执行，18 通过、2 失败。第 2／3 次之间产品源码未改，但没有一次最终十二项全量运行。本目标三次预算已用完，不进行第四次或换 fixture／filter 重跑。[结构测试](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-collection/ModelAndGestures.test.tsx) 与 [页面测试](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-collection/Collection.test.tsx) 使用 label／testID、相机推导的 target-relative 框选点和相对 drag；所有 UI timeout 均 60 秒。没有固定坐标试错。

## 模型视觉审查

全部为实际 NSH/macOS **进程内绘制**。原始日志明确 WindowServer picture blank，不是 WindowServer 实拍。每项明确请求 setViewport，但 PNG 文件头显示实际图高仅 1834 像素，不能把请求高度当作实际窗口高度；按横向 2× 比例换算的绘制区高为 917 点。未采集独立 WindowState；macOS 屏幕／窗口尺寸约束是原因假设，不冒称已证。初版离线证据脚本错误断言请求高度等于 PNG 高度并停止，已修正记录，未重跑渲染。模型已实际打开五张图片，当前图片可辨识；结构断言没有替代视觉判断。

| 状态 | 请求点数／实际 PNG 像素 | 观察与边界 |
| --- | --- | --- |
| [浅色集合选择](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-selected-light.png) | 1440×1100／2880×1834 | 五个未锁定节点描边清楚，锁定 output 未选；集合按钮与内容可读，未观察到新重叠或裁切。 |
| [浅色注释全景](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-annotations-light.png) | 1440×1100／2880×1834 | 便签、居中粗体文字及四种形状均可辨认，颜色／标签清楚。 |
| [文字编辑结果](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-annotation-editor-light.png) | 1440×1100／2880×1834 | 32 字号、右对齐和非粗体结果可辨认，文字换行后自然增高。旧宽度控件虽可见，本轮未操作它，不能补算旧宽度验收。 |
| [深色只读注释](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-annotations-readonly-dark.png) | 800×1000／1600×1834 | 六个注释及集合描边完整；复制／删除禁用，工具自然换行，未观察到裁切。53% 为概览，不宣称 100% 正文验收。 |
| [深色 Unknown](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-unknown-dark.png) | 800×1000／1600×1834 | 结果未知提示和禁用控件清楚。副本与原件按官方 16 点位移相叠，这是复制规则，不能声称自动排版无重叠。 |

## 更新后的剩余矩阵

| 范围 | 尚未实现／覆盖未证实 | 已实现未完成验收／具体限制 |
| --- | --- | --- |
| 工作流集合／注释 | 跨工作流剪贴板集合、inline 编辑完全对齐 | 本阶段独立 TSX 通过；macOS 保持 Shift 与 raw shortcut 的实际分发、系统取消／多触点、超长固定高度 note／shape 内容尚未验收。原图目标、锁定、版本和 Unknown 具备上述夹具证据。 |
| 其他画布功能 | 直接拖线、小地图、pin、完整绘图快捷键、逐帧节点移动预览、官方 glide 动画 | 相机、笔迹、旧节点宽度与图字段验收仍各按原报告；本目标不得作为旧笔迹边缘连续性／窄宽度第四次运行的通道。 |
| 工作流运行／版本 | 完整伴随聊天等官方交互 | 原运行记录／版本链路的实际 Host、实时推送及最终集成未验收；旧预算保持。 |
| 整体客户端／发行 | 最终发行包 | 最终全部 TSX／native 联合运行和统一类型仍未验收；统一 check 已停三次，不重置。 |
| 聊天／线程 | 线程历史分页、线程上传读取、交互式 Agent 安装／登录终端 | 真实 Host 流式／附件／审批／reaction 未验收；文本 JSON 引用不是 Host 原生引用绑定或已验证 Bot 理解。 |
| Connector／Routines | Agent PTY 终端、系统工作目录选择、完整实时运行对齐 | 已接冻结 OAuth／配置编辑／Webhook；最后 native、生产服务、下部源编辑／Unknown、跨操作禁用／刷新异常均保留原缺口，不重跑三次目标。 |
| Library／Memory | 系统保存 adapter、未加载原消息能力、完整外部资源网页支持 | 最终内容真实性和 Host 未验收；不发明 Memory 编辑／删除／恢复或 Library 不存在的官方操作。 |
| Remote | 产品原生绑定与入口，SSH native 可用能力 | 入口仍 unavailable，无实例化／配置／start；生命周期与回执状态层未运行，Unknown 恢复契约不足，编译／Remote 三次限制保持。 |
| 系统／Usage／Network／设置 | 实时通话、设备选择、屏幕／控制与完整官方对齐仍缺 | 系统 picker／clipboard／抓图已冻；其他已写页面最终 native／服务／产品验收未完成。 |

已证事实：当前生产 TSX 页面在隔离 QuickJS/macOS 夹具运行；保存请求使用原 workflow ID 和 baseRevision，副本不替换原数据；68 个 native 独占文件及正常 index 与阶段起点一致。没有改 native、启用 Remote、访问生产／凭据／Host／SSH／OAuth／Webhook 或查询其他线程。源文件、日志、截图 hash、实际尺寸、调用计数和未验收项见 [证据清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-collection-evidence.json)。

剩余假设：完整客户端与冻结 native 可在历史诊断修正后联合构建、真实 Host 接受最终 graph，以及设备事件符合声明；本阶段不证明这些假设。后续有两个实质不同方向：继续官方画布剩余交互的源码实现并在明确合法的新验收条件下集中验证；或先解决既有统一构建／真实隔离环境阻断，验收已写端到端功能。当前集合／注释预算已满，不能用新名字继续细分本阶段验收；也不把剩余所有客户端能力一概称为已被熔断禁止实现。

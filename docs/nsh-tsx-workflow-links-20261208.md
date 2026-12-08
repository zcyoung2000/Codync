# 工作流直接拖线、小地图与本机置顶，2026-12-08

三个功能已接入生产 TSX 源码。隔离 NSH QuickJS/macOS 画布的直接拖线具备通过证据；小地图跳转、置顶存储／侧栏打开及只读门控有结构化断言和实际截图。**生产页面连线保存与 Unknown 两个原生用例仍失败，整个目标未通过验收。** 三次调用已用完，不进行第四次或以新 filter／路径／线程重跑。当前分支 codync/nsh-tsx，无 commit／push／merge。

## 官方语义与本轮实现

Electron 只读基线仍为 4e24cd9faf3fdf8fffb6799e88dbc61d128b535b，读取了官方 [WorkflowCanvas.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowCanvas.tsx)、[WorkflowNodes.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowNodes.tsx)、[workflow.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflow.ts)、[WorkflowMinimap.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowMinimap.tsx)、[camera.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/camera.ts)、[pins.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/pins.ts) 和 [WorkflowPins.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowPins.tsx)。没有访问官网最新版来替代固定版本。

NSH 固定 v0.8.0 commit 为 9a8afffa70042b74600217e0862ae7e364635e61。读取了生成的 [事件／ViewRef 声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/types.d.ts)、[Storage 声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/index.d.ts)、[测试声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/test.d.ts)、官方 [responder 文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/touch-and-gestures.md) 和 [测试文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/testing-and-trace.md)。没有 React／DOM 或新 Rust UI。

- [connections.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/connections.ts) 和 [WorkflowCanvas.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowCanvas.tsx)：官方端口种类与 Yes／No 分支，从实际端口直接开始，即使默认工具是 pan；没有要求用户切换自定连接工具。使用 NSH responder 占有指针，起点图坐标加页面指针位移／捕获倍率计算终点。捕获 workflowId、原 graph 对象、pointer、tool、scale；只读、Unknown、身份／图／工具变化、多指和取消均拒绝提交。正常 release 只提交一个既有 connectWorkflowNodes 图编辑，沿用草稿、GraphHistory、保存 ID 和 baseRevision。取消／release 无异步 measure 回调。连线与端口使用实际测量节点高度。
- [WorkflowMinimap.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowMinimap.tsx)：官方 160×100 地图、80 点世界边距、节点矩形、当前视口和点击居中。自然高度来自已有 onLayout；note／shape 保留固定高度。只改变相机，不生成 graph／Host mutation；正在拖动或绘图时不跳转。开关沿用官方 Zoom 的地图语义。
- [pins.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/pins.ts)、[WorkflowPins.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowPins.tsx)、[WorkflowsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowsPage.tsx) 和 [MainWindow.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/MainWindow.tsx)：官方 pin 是本设备的快捷入口，最多 20，新增追加、超限移出最旧项，不修改 Host graph／enabled。生产页面提供明确“本机置顶”，工作流列表及 Bot 侧栏提供快捷打开；使用官方 NSH Storage，串行持久化成功后更新投影，读取损坏不覆盖原内容，写入失败保留上次已存值且不自动重试。官方按 computerId 分区；当前 Session 无稳定 computerId，且 Remote 禁用，因此只实现本机 Host 分区，没有伪造 ID，也不声称多电脑或手机共享偏好已对齐。侧栏读取 summaries 通过已有 global workflows 方法，无旁路 IO。

## 三次集中验证与根因

[预检清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-preflight.json) 核 34 个相对依赖，外部只有 nsh、nsh/base、nsh/desktop、nsh/test；[独立配置](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-links/nsh.json) 为 dependencies:{}，无 rust／root／Session。两个 App 入口都在预检闭包内。仅使用已有 runner，CARGO_NET_OFFLINE=true。没有启动长程序、实际 Host 或应用 Rust 构建；无须 start_dev_server。早期工具可用性探测未找到所指的本地 debug CLI／tsc，没有执行统一 check、类型检查或编译。

| 调用 | 结果与确切限制 |
| --- | --- |
| 1 | [Model 日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-model-1.log)：5/5，346ms。官方 ports／小地图计算比对，身份／取消／单次 release，存储并发／容量／失败保留，以及 headless 多指／取消。 |
| 2 | [原生日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-native-2.log)：1/3，16.6s。独立画布三连线、分支和相机不动通过。两个页面场景未命中输入口，未进入保存／Unknown。连续两次同类页面动作失败后停止，读取 label／日志／声明和实现；没有像素微调。 |
| 3 | [最终原生日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-native-3.log)：1/3，17.5s。改为起点位移计算后独立画布仍通过；页面两个场景仍失败。同次调用中，置顶实际 Storage 写入、卸载后侧栏快捷入口、重新打开原工作流、零 Host mutation，以及小地图跳转不改图、只读端口 disabled 均执行到断言，但它们位于最终失败的完整用例内，不能报整例通过。 |

共八个已写用例，六个完整用例有通过证据；十一用例次，七通过／四失败。没有最终全量通过。原生最终调用重跑通过的独立画布用例，是因为生产拖线实现已改变；没有隐瞒重复执行。测试均 60 秒 timeout，使用稳定 testID 和布局数据，没有固定坐标试错。

源码根因已明确：[NSH Screen::layout_nodes](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/crates/nsh-testing/src/screen.rs:499) 明确忽略 transform；native drag 的 by 是屏幕点数。夹具把两个 app.layout 原始坐标直接相减，没有乘相机 scale。日志原始横向差为 116；独立画布约 105% 时误差偶然仍落在端口范围内，而页面 76%／44% 时会拖过终点。起初将失败归为跨容器 measure 的解释没有被证实；改成位移计算去除了异步风险，却未修复夹具的倍率错误。

预算结束后只做静态修正：[Native.test.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-links/Native.test.tsx) 通过页面转发已有 Canvas 相机回调取得精确 scale，再转换同一变换父容器内两端口差值；没有使用四舍五入的百分比、硬编码倍率或增加新 Host 字段。页面回调转发、修正后的夹具均未执行／类型检查／重新截图。不得把静态根因与修正当作运行通过或推定产品正确。

## 实际截图与模型审查

六张最终文件均已用模型视觉能力逐张打开。来源是实际 NSH/macOS 进程内绘制；第二次日志明确 WindowServer 图片为空。第三次不是系统实拍，不把旧 fallback 警告未重复打印解释成 WindowServer 成功。第三次同时记录实际 WindowState，1200×800 点→2400×1600 PNG，800×800 点→1600×1600 PNG；这次没有请求超屏高度，也没有用请求高度替代实际尺寸。

| 截图 | 模型观察与边界 |
| --- | --- |
| [独立画布连线](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-ports-light.png) | 四节点、三条线、Yes／No 分支完整可辨，标签与端口清楚；未观察到此状态新增裁切。未截图中途拖线预览。 |
| [侧栏置顶](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-pins-roster-light.png) | 实际 WorkflowPins 组件在 Bot 侧栏占位上方，名称清楚。这不是最终 MainWindow 整体截图。 |
| [置顶页面拖动前](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-page-before-drag-light.png) | 置顶动作、快捷入口和小地图均可读；地图节点对比度足够，右下浮层遮住部分 output 卡，查看该内容需关闭地图。 |
| [失败后的生产页面](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-page-light.png) | 拒绝连线提示清楚，保存保持禁用；没有成功连线，不是保存验收图。 |
| [深色小地图跳转](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-minimap-dark.png) | 地图矩形／视口边界清楚。跳转后部分执行卡处于视口外，符合局部导航。 |
| [深色窄窗只读](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-readonly-dark.png) | 工具换行、标题／置顶与小地图清楚。44% 节点正文仅概览；地图仍覆盖 output，不能称全部正文或 Unknown 验收。 |

截图、源文件、日志 hash、实际窗口尺寸、68 native 文件及正常 index 的末态比对见 [证据清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-links-evidence.json)。本轮未删除源码或产物，未改 native 独占目录／用户 index／官方 Electron／账号／凭据，未查询其他线程；Remote 继续 unavailable，未实例化或 start。

## 剩余矩阵及停止边界

| 范围 | 尚未实现 | 已实现但未验收／阻断 |
| --- | --- | --- |
| 本轮拖线 | 官方空白处松开后带原连接的新节点菜单、完整快捷键 | 精确倍率夹具修正未运行；生产页连线保存／撤销／revision／Unknown 本轮未到达。三次预算已满；物理取消、多倍率端口对齐和预览截图未验收。 |
| 本轮小地图／置顶 | 稳定 computerId 后的多电脑置顶分区 | 小地图跳转／不改图和本机置顶写入／侧栏打开有局部证据。取消置顶 UI、真实重启持久化、最终 MainWindow、真实 Host 尚未验收；不把进程内重新挂载当重启。 |
| 其他画布 | 跨工作流剪贴板集合、完整 inline 编辑／绘图快捷键、逐帧节点移动和 glide 动画 | 多选／注释、旧窄宽度、笔迹边缘连续性、旧相机均沿用原报告和熔断，不重做或追加验收。 |
| 工作流运行／客户端发行 | 完整伴随聊天、最终发行包 | 实际 Host 实时推送、全部 TSX/native 联合类型与最终产品运行仍未验收；统一 check 已停。 |
| 聊天／线程／系统 | 线程历史分页、线程上传读取、交互 Agent PTY、实时通话／设备／屏幕控制 | 实际流式、附件／审批／reaction、真实系统 picker／clipboard／抓图保持原限制；文本 JSON 引用不冒称 Host 原生绑定。 |
| Connector／Routine | Agent PTY、系统工作目录选择、完整实时运行对齐 | OAuth／配置编辑／Webhook 已接冻结源码；真实 Host、最终 native、跨操作禁用／刷新异常／下部编辑／Unknown 原验收缺口及三次预算保持。 |
| Memory／Library | 系统保存 adapter、未加载原消息能力、完整外部资源网页支持 | 内容真实性／真实 Host 最终验收待完成；不发明官方未提供的编辑／恢复等操作。 |
| Remote | 产品绑定与入口、SSH native 可用能力 | 入口禁用；生命周期／Unknown 恢复、最终编译／Remote 验收仍阻断，绝不通过本轮 UI 测试绕过。 |

已证事实是当前生产 TSX 画布／页面组件在隔离 QuickJS/macOS 中实际运行，pin/minimap 使用 NSH 自带能力且本轮 Rust 桥改动为零；上述失败和局部证据全部保留。剩余假设是倍率修正后用例能通过、生产 graph mutation 和冻结 native 能正确联合运行、真实 Host 接受最终图，当前证据不证明它们。

后续有两条实质不同路径：保留源码与已写静态修正，待明确合法的验收条件解决本目标，不以换名字／filter／线程追加第四次；或优先处理既有统一构建与隔离环境的具体根因，形成新的合法产品／Host 验收条件。本轮停在明确验收阻断，不添加无依据的小功能，不声称完整 NSH 客户端可用。

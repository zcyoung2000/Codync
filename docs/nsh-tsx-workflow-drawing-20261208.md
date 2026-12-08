# 工作流笔迹：TSX 实现与剩余矩阵，2026-12-08

本阶段已在生产 WorkflowsPage 接通已保存笔迹的显示、画笔、荧光笔和橡皮擦，沿用图草稿、撤销／重做、`saveWorkflowGraph` 与原始 `baseRevision`。在独立 NSH 0.8.0 QuickJS/macOS 目标运行了八个不同用例，分三次共九次用例执行通过；不是最终八项一次全量通过，也不是 native Session、真实 Host 或完整产品验收。

原画布平移／缩放／适配此前已完成，见 [相机阶段报告](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/docs/nsh-tsx-workflow-camera-20261208.md)。本轮没有重跑其用例、节点宽度、Connector/Webhook、Remote、统一 check 或其他被冻结目标。本轮不再清理必要 Rust，删除源码／产物数量均为零。

## 官方依据和实际修改

只读官方 Electron 参考为 commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`：

- [WorkflowCanvas.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowCanvas.tsx) 的绘图手势、采样和 SVG 路径顺序：画笔宽度 `2.5/scale`、荧光笔宽度 `14/scale`，采样距离 `1.5/scale`；笔迹在节点下方。
- [edit.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/edit.ts) 的 `addStroke` 和 `eraseStrokes`：橡皮擦按半径 `8/scale` 命中采样点，删除整条笔迹，不改变节点／连线；不臆造线段相交命中规则。
- [workflow.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflow.ts) 与 [Host graph.rs](/Users/Henry/code/Codync/official-electron/host/src/workflows/graph.rs)：`Stroke{id,brush,color,width,points}`，最多 500 条笔迹、每条 2000 点、graph 1 MiB，有限坐标绝对值不超过 1,000,000。

NSH API 来自固定 v0.8.0 commit `9a8afffa70042b74600217e0862ae7e364635e61` 的 [raw touch／responder 绘图范例](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/touch-and-gestures.md)、[Canvas 文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/elements/canvas.md) 及生成的 [TouchProps／GestureResponderEvent 声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/types.d.ts)。未使用 Web DOM、React 事件或新增 Rust UI。

[drawing.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/drawing.ts) 负责有限图契约、原始 graph 对象和 workflow 身份、手势起点倍率、采样与整条擦除。单次绘图／擦除只在 release 提交一个图编辑，取消不产生撤销历史。切 workflow、图被替换、只读、工具切换、第二根手指、原生手势中断或卸载均丢弃进行中的手势。超过限制明确拒绝该次绘制，不截断、不自动拆分、不丢弃原始笔迹。

[WorkflowCanvas.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowCanvas.tsx) 直接使用 NSH Canvas、responder 和合并触点采样。绘图输入层不含子节点，因此文档定义的 `locationX/locationY` 属于绘图层自身；不用固定窗口偏移推测坐标。绘制时冻结相机导航，笔迹渲染与节点共享既有相机变换。新笔迹将当前实际前景颜色写入 `color`，保证浅／深色新笔迹可读；读取保留已存颜色。荧光笔沿用官方粗线规则，没有擅自新增透明度字段。节点标题／编辑按钮同时改读实际节点内容，不再依赖 Host 不接受的 `fields.title`。

[WorkflowsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowsPage.tsx) 传入现有草稿编辑函数，原节点、连线、工作流 ID 和保存版本保持原语义。pending／Unknown／离线时阻止新图编辑；新绘图控件同步禁用。首轮截图暴露 Unknown 时撤销按钮仍可点，且旧 travel 会先消费本机历史再被编辑函数拒绝；现已在 travel 入口和两个按钮同时封锁，受影响用例复验通过。没有把 Unknown 显示为成功、ACK 或自动重发。

上一阶段的九种节点字段、Cron 时区同步和条件端口／分支预检已存在，原 [authoring 日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-authoring-1.log) 为 8/8；本阶段未重跑该目标。[graph.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/graph.ts) 此次只将笔迹校验接入已有保存前检查。真实 Cron、Rust regex、实时 Bot 资格和最终保存仍由 Host 判断。

## 验证范围、计数与视觉

[预检](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-preflight.json) 核对了 25 个相对依赖文件。外部导入只有 nsh、nsh/base、nsh/desktop、nsh/test。[独立夹具配置](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-drawing/nsh.json) 为 `dependencies:{}`，不导入实际 Session／Remote 或 IO。执行均设置 `CARGO_NET_OFFLINE=true`，使用已有 macOS runner；日志没有触发应用 Rust 构建。没有真实 Host、账户、Keychain、SSH、Cloud、OAuth、安装或 Webhook 操作。

| 本目标调用 | 执行范围 | 结果 |
| --- | --- | --- |
| 1 | 画笔／荧光笔实际 wire、倍率与采样、整条擦除、撤销历史、原身份失效、取消／限制、实际页面绘图／擦除／Unknown | 7/7，20.8 秒，exit 0；[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-1.log) |
| 2 | 只复验 Unknown 绘图／撤销封锁，更新深色截图 | 1/1，6.6 秒，exit 0；[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-affected-2.log) |
| 3 | 一个新增实际节点覆盖用例：笔迹不拖动／打开节点，保存保留节点字段、位置和原始 revision | 1/1，4.4 秒，exit 0；[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-overlap-3.log) |

[Drawing.test.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-drawing/Drawing.test.tsx) 使用官方只读桌面 validator 作独立结构对照；实际页面仍通过脚本 FeatureClient，不冒充 native 或 Host。UI 以 testID／label 定位和相对 drag 驱动，每项 timeout 60 秒；没有固定坐标试错。八个不同用例分三次执行共九次通过，首轮早于 Unknown 撤销修正，后两轮只执行受影响或新增用例，**没有最终全量复验**。本方向已使用三次运行，不做第四次或改名／filter 重跑。

截图全部来自真实 NSH/macOS **进程内绘制**；日志说明 WindowServer 图像为空，不能称系统实拍。窗口尺寸在每项测试中显式设置。模型实际打开并查看以下四种状态（Unknown 使用修正后的最终图）：

| 截图 | 窗口点数／PNG 像素 | 模型观察与限制 |
| --- | --- | --- |
| [浅色两种画笔](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-brushes-light.png) | 1300×850／2600×1700 | 细／粗笔迹清楚，圆端可见，绘图工具完整，无观察到的新重叠或裁切 |
| [深色已存笔迹／只读](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-saved-dark.png) | 800×650／1600×1300 | 已存橙／蓝笔迹显示，工具自然换行且完整，绘图禁用 |
| [深色 Unknown](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-unknown-dark.png) | 800×650／1600×1300 | 结果未知提示清楚，新增白色笔迹与已存颜色可辨认，绘图／撤销／重做／保存均呈禁用状态 |
| [执行节点上绘图](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-step-light.png) | 1300×850／2600×1700 | 节点内容派生标题和按钮清楚，未打开编辑面板，卡片位置未观察到移动；该段笔迹完全被卡片遮住，不能仅据此图辨认该笔迹或确认节点边缘的连续绘制层次 |

PNG 像素尺寸由文件头核对，四张均为窗口点数的 2 倍；工具展示的缩略尺寸不能当原始 PNG 尺寸。数据断言、可访问文本与几何均未替代模型视觉审查。真实鼠标／触控笔设备、原生取消与第二触点的完整调度、节点边缘笔迹连续性、超过 1 MiB 时的实际 UI 告警未单独运行验收；只具备相应源码保护或纯模型证据。受影响用例复验时沿用了截图文件名，首轮 Unknown PNG 被最终修正图替换，未另存本地副本；首轮原始日志与此前工具视觉输出仍在，不能声称首轮 PNG 也独立保留。

## 精确剩余矩阵

“已实现未验收”指源码存在而缺相应最终链路证据；夹具通过不提升为真实 native／Host 通过。“尚未实现”仍是交付缺口，不因本阶段通过而消失。

| 范围 | 尚未实现／覆盖未证实 | 已实现但未完成验收 | 熔断或外部依赖 |
| --- | --- | --- | --- |
| 整体客户端／发行 | 最终发行包 | 最新全部 TSX 与冻结 native 联合运行、统一类型及打包 | 统一 check 三次历史保持，不能等价第四次；需明确根因和合法新验收条件 |
| 聊天／线程 | 线程历史分页、线程上传读取；交互式 Agent 安装／登录终端 | 流式、附件、审批、reaction、线程操作的实际 Host；文本 JSON 引用的新线程不等于 Host 原生引用绑定或已验证 Bot 理解 | 原综合批次、线程列表／模型、引用线程和指定键盘方向限制保持；终端／流式能力需要精确桥契约 |
| 工作流图／画布 | 多选集合编辑、直接拖线、小地图、pin、完整文字／便签／形状专用渲染、官方绘图快捷键 | 图字段保存前检查；本轮笔迹在独立 QuickJS/macOS 运行；实际 Host 保存、物理 wheel／pinch／触控笔、取消、多触点及完整集成仍未验收 | 旧相机、宽度、authoring 的历史计数不重置；新 drawing 已三次，不等价第四次；节点宽度窄窗缺口保留 |
| 工作流运行／版本 | 完整伴随聊天等官方交互 | 运行、步骤、版本操作的实际 Host、实时推送与最终集成 | 原运行记录目标限制保持 |
| Connector／OAuth | Agent 交互终端 | 冻结 native 新增八项测试、真实登录／保存；跨操作禁用、刷新异常、下部源编辑／Unknown 页面仍未验收 | Connector/Webhook 三次记录不重跑；桥曾违规误跑早期 cargo check 不构成通过、无预算重置 |
| Routines／Webhook | 完整系统工作目录选择与实时运行对齐 | 排程与 Webhook 读取／轮换的真实 native／Host、敏感输出生命周期 | Webhook 同目标不重跑；系统选择方向冻结 |
| Library／文件 | 系统保存 adapter、未加载原消息时的能力、完整外部资源网页支持 | rename／回复、最终 native 内容读取、其他平台容器 | 原 Library 综合与静态容器目标限制保持；缺桥保存能力不可用 raw IO 旁路 |
| Memory | 官方不提供的编辑／删除／恢复不添加 | 最终 Session envelope、内容真实性和实际 Host | 原综合批次限制保持 |
| Remote | 产品原生绑定／入口；SSH 可用 native 能力仍缺失 | 生命周期、身份 admission 屏障、原 scope 回执与终态 ACK 状态层 | 编译／Remote 测试熔断，Unknown 恢复契约不足；入口禁用，无实例化／自动 start |
| 系统／语音／屏幕 | 实时通话、音频设备选择、屏幕／实时控制 | 听写、朗读和系统能力的最终产品验收 | picker／clipboard／系统抓图冻结；不改权限、凭据或生产环境 |
| Usage／Network／设置 | 完整官方功能对齐仍未证实，不能凭页面存在标完成 | 已写页面最终 native／服务与产品验收 | 不借新夹具重跑旧综合目标，不做生产服务操作 |

## 已证事实、假设与后续路径

已证：TSX 产品页面直接运行上述独立 QuickJS/macOS 绘图交互；实际保存请求包含原始工作流 ID／revision 与官方笔迹数据；Unknown 不自动重发。68 个桥独占文件及正常 index 与阶段起点一致，见 [证据清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-drawing-evidence.json)。本轮不改桥活动树、不查询其他线程、不开 Remote、不访问生产，也无 commit／push／merge。

剩余假设：当前所有 TSX 与冻结 native 能联合构建，实际 Host 接受最终 live-context 图，以及物理输入调度与文档一致；本轮没有验证它们。仍有可独立推进的必要功能，不能声称整体完成或无路可走。两个实质不同的后续方向是：依据官方 selection／annotation 契约推进纯 TSX 的集合编辑和专用注释渲染；由主会话协调已熔断目标的根因、准确缺失桥契约及合法隔离验收条件，再完成整体构建和实际 Host／发行验收。两者均不能重置既有失败预算。

工作保留在原 `codync/nsh-tsx` worktree。本轮启动的三个测试命令均已退出并收取结果，没有本轮待收取的后台结果。

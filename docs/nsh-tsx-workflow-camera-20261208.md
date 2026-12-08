# Workflow 画布平移、缩放与适配，2026-12-08

本阶段已把相机功能接入实际 TSX WorkflowsPage，并在 NSH 0.8 QuickJS/macOS 独立夹具执行。默认拖动平移、缩放按钮、恢复 100%、适配节点边界已运行；相机操作保持 graph 和保存状态不变。客户端整体、真实 Host 和打包仍未验收。分支为 `codync/nsh-tsx`，无 commit、push、merge。

## 官方依据与实现

只读来源是 official-electron commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b` 的 [camera.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/camera.ts)、[WorkflowCanvas.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowCanvas.tsx)、[WorkflowZoom.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/WorkflowZoom.tsx) 和 [workflow.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflow.ts)。官方默认工具是 pan；按钮每步倍率 1.2、范围 0.25–2；按钮绕视口中心缩放，百分比按钮恢复 100%；fit 用节点边界和 64 点边距。极大图受最小倍率约束，不能保证任何图都全部同屏。

NSH 依据是本地官方 v0.8.0 checkout `9a8afffa70042b74600217e0862ae7e364635e61` 的 [View 事件文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/elements/view.md)、[原生手势文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/touch-and-gestures.md)、[变换文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/modules/style-reference.md) 和 [测试文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/testing-and-trace.md)。事件声明明确区分 NSH 的 `deltaMode: points|lines`、`modifiers.control/platform` 和 touchpad `onPinch.delta`，没有使用 DOM/React 事件契约。

[camera.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/camera.ts) 实现纯相机计算，沿用官方倍率、锚点、fit、Control 精确 wheel 比率 0.007 及其他 modifier wheel 比率 0.002。NSH touchpad pinch 的增量按文档转换为 `1 + delta`，普通 wheel 平移；非法缩放因子不污染状态。

[WorkflowCanvas.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowCanvas.tsx) 用 NSH 原生 pan/AnimatedValue 移动相机，以同一相机变换节点和连线；`onLayout` 读取真实视口和节点自然高度。切换 workflow 后重置工具和相机，数据 ready、布局稳定后首次适配。手动导航后不因 graph 更新反复自动适配。空图适配到视口中心。边界可含负坐标，不再依赖只支持正坐标的嵌套 Scroll。

[WorkflowsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowsPage.tsx) 实际接入该组件。查看/版本只读时仍能导航。节点移动改为显式选择工具，按开始时倍率把 surface 位移转换为 graph 位移；保留原 workflow、节点对象和 id，遇切换、节点更新、取消、只读或锁定不提交。相机 pan 默认优先，包括节点卡片上开始的拖动。节点编辑按钮经实际变换后的命中测试。保存仍走原 graph 草稿/历史/baseRevision，未新增 Host API 或 Rust UI。

## 独立验证与计数

这是用户本轮明确指定的新画布导航目标。不是旧节点宽度、统一 check、Remote、线程列表、引用线程或运行记录的改名重试。旧目标均未执行。

执行前 [依赖与边界快照](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-preflight.json) 核 21 个相对依赖、4 个外部入口，外部仅 nsh/nsh-base/desktop/test；[独立 nsh.json](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-camera/nsh.json) 为 `dependencies: {}`，无 rust。使用已有预构建 runtime，设置 `CARGO_NET_OFFLINE=true`。没有应用 Rust crate 的构建或测试，没有网络、账户、Keychain、Host 或 native Session。测试未打开生产 App；它们加载生产 TSX 页面/组件和脚本 FeatureClient。

| 本目标调用 | 范围 | 实际结果 |
| --- | --- | --- |
| 1 | 相机数学/NSH wheel 映射与实际 macOS 组件、WorkflowsPage | 6/6，17.8 秒，exit 0；[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-1.log) |
| 2 | 新增缩放后节点移动，并补开始时身份/倍率保护，仅执行受影响三个原生交互用例 | 3/3，11.1 秒，exit 0；[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-native-2.log) |
| 3 | 最终页面截图，新增窄窗 100% 可读状态，仅页面用例 | 1/1，10.8 秒，exit 0；[日志](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-page-3.log) |

总计七个不同用例、十次用例执行，**不是最终七项一次全量通过**。本方向已用三次调用，不进行第四次，也不通过更换路径/filter重置计数。纯计算源码从首轮后未修改；最后产品源码的手势用例来自第二轮，页面用例来自第三轮。`git diff --check` 通过。最终来源 hash、日志/截图 hash、68 个独占 native 文件和 index 比对写入 [证据清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-evidence.json)。

[Camera.test.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-camera/Camera.test.tsx) 结构化断言包括负坐标边界/64 点边距、极限倍率、锚点不漂移、graph 不变、相机 pan 与节点移动互斥、缩放位移换算、锁定和只读不编辑、空画布与原 workflow 身份、变换后的按钮命中，以及实际页面零 Host mutation/保存仍禁用。控件用稳定 testID/label 定位，不使用固定像素坐标试错；每项 UI timeout 60 秒。

## 真实截图视觉审查

全部截图来自实际 NSH/macOS 进程内绘制。日志明确 WindowServer 图像为空；不能表述为系统实拍或正式产品验收。每个测试先调用 `setViewport`，没有复用上阶段 Window 初值覆盖尺寸的错误。

| 状态 | 实际窗口点数 | PNG 像素 | 模型观察 |
| --- | --- | --- | --- |
| [浅色适配](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-light.png) | 1200×800 | 2400×1600 | 导航条及三节点/两连线完整，未观察到新控件重叠或节点裁切；52% 是适配概览 |
| [深色适配](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-dark-800x600.png) | 800×600 | 1600×1200 | 原有编辑工具自然换行；相机按钮完整，三节点同屏；25% 正文太小，只能视为概览 |
| [深色 100%](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-camera-dark-100percent.png) | 800×600 | 1600×1200 | Approval 标题、正文、按钮可读，导航条无观察到的裁切；其余节点在当前视口外，连线按视口边界裁切，符合 100% 局部查看 |

模型实际查看上述最终三个文件；没有用布局数值或字符串断言替代视觉判断。本轮没有打开节点宽度面板或执行旧宽度测试，**旧节点宽度窄窗仍未验收**。

## 准确剩余边界

已证：生产 TSX 相机/页面在隔离 QuickJS/macOS 绘制中运行；直接使用 NSH 的 pan、layout、transform，没有新 Rust 桥；结构与视觉证据限于上述 fixture 状态。新 native 源码改动为零，68 个既有 native 文件及正常 index 与本阶段起点一致。Remote 仍绑定 unavailable，没有构造、configure、start 或真实账户操作；桥线程未查询/打断，未审入新冻结包。本轮删除旧源码/产物数量均为零。

未证：物理滚轮/触控板 pinch 到平台事件的完整链路（只有精确类型映射与纯计算断言）、手势取消/跨 workflow 迟到事件的真实系统调度、真实 Host 保存、正式 App 集成与其他平台。初始适配和按钮适配为即时更新，未接官方 200/240ms glide 动画；本轮没有快捷键/空格临时 pan、中键、小地图、框选或直接连线。选择拖动仍在结束时提交节点位置，未实现逐帧节点拖动预览。这些都不计作官方完整画布对齐。

剩余假设是完整 TSX 与冻结 native 在已有类型修正后能够联合构建、Host 接受最终 graph，以及实际设备 wheel/pinch 行为与文档一致。统一 check、Remote 与旧宽度方向的历史熔断不因本阶段成功重置。两条不同后续路径仍是：按官方 selection/minimap 契约推进独立纯 TSX 功能；或等桥主动交 Connector/OAuth/webhook 冻结材料后核准确前置再接线。正式构建/真实服务验收需要先解决既有熔断根因和合法验收条件，不能把新画布测试当作绕过通道。

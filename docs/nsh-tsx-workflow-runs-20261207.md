# Workflow 运行记录与回执接线，2026-12-07

已把运行分页、步骤详情、发送前状态复核及原目标回执保护接入实际 TSX Workflow 页面。本轮是独立功能实现与 NSH QuickJS/macOS 夹具验收，**不是新 native 构建、真实 Host、实时运行推送或完整重写交付验收**。

工作保留在 [现有 worktree](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50)，分支 `codync/nsh-tsx`；没有 commit、push、merge、正常 index 修改或后台遗留进程。本轮删除 0 文件；此前已核原内容的 37 个旧 Rust UI 源文件及 8 个过期产物清理不重复。必要 Runtime、用户数据、交付材料及其他 worktree 未清理。

## 与上一阶段的关系

当前树已经有选中线程模型/选项控件及完整冻结前置。本轮只复核新增交付的 SHA-256 为 `f9db7d17e8425dcd26bb838035627a330005913ec0e62ec1124ee13aed2107e4`，与 [既有整合记录](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/docs/nsh-tsx-thread-model-20261207.md) 相符；没有重复五阶段审计、叠套补丁或复制桥活跃树。已审入 native 终态仍为 `43f00b383437c4029ba2acbbcea5597b685a5bf5`。本轮没有写入 `nshm/**` 或 `nsh-client/ext/codync-native/**`，没有实例化/配置/启动 RemoteSession，Remote 产品入口保持禁用。

## 实际功能增量

- [WorkflowsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowsPage.tsx) 的运行记录页改用 [WorkflowRuns.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowRuns.tsx)。不再保留跨工作流的旧 runId。发起运行的迟到回执也不会导航或填充新选择的页面。
- [runs.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/runs.ts) 按官方 `workflowRuns {id,limit:20,before?:{startedAt,id}}` 分页，核对降序复合游标、重复项、hasMore 与预算；失败保留已加载列表及详情。本地最多加载 500 条，明确提示上限。刷新重新读取最新一页；原选择若已不在该页则清除详情并说明，不把旧运行挂到新列表。
- `workflowRun {runId}` 只接受已从当前工作流列表选择的 ID，详情必须同时匹配实际 `run.id` 与 `run.workflowId`。切换工作流、往返选择、离线、卸载或后发读取均会使旧读取失效。没有为读取注入 selectedBot，也没有编造 Host 字段。
- 步骤分别展示输入、输出、错误、尝试次数和 Host 截断提示；运行卡展示开始/结束、来源、状态、运行 ID。终态运行禁用停止，审批仅限实际待审批步骤，重试仅限实际失败步骤。
- 停止/审批/重试先重新读取原 run，复核当前选择、实际状态、步骤 id/nodeId/requestId/attempt，再经既有 `FeatureClient.mutate` 与冻结白名单发送。Host 方法仍严格只有 `{runId}`、`{stepId}` 或 `{stepId,approved}`。此处没有官方 CAS；最后一次读取之后的外部并发竞争不能据此宣称已消除。
- 页面只将匹配目标且 `evidence.kind=accepted` 的回执展示为“请求已受理”，不会乐观写入完成/停止/批准状态。同一步骤的相反审批与重复受理意图被封锁。Unknown 在同一长寿命 FeatureClient 的切页、卸载与重开间保留；刷新不能解锁或自动重放。最多保留 64 个本机运行操作目标，达到上限后禁用新目标并提示；不是跨进程持久化。
- [共享 MutationResult](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/contracts.ts) 只新增可选应用元数据 `target`，[store.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/store.ts) 返回既有不可变捕获目标。这不是 Host 新字段。若 store 返回同域另一个旧 Unknown，adapter 单独保留原 id/method/target，不将其改挂到新运行；Unknown 继续不 ACK。既有 native 身份核对和 terminal ACK 规则不改。

## 契约来源

只读核对现有官方源码及 NSH v0.8.0，不进行真实网络调用：

- [官方 Workflow API](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/api.ts)：分页、详情与操作请求字段。
- [官方 Host run_detail / runs_page](/Users/Henry/code/Codync/official-electron/host/src/workflows/run.rs)：真实详情包含 workflowId；分页采用 `(started_at,id)` 降序复合游标；步骤的输入/输出/错误是不同字段。没有因桌面侧 RunDetail 类型省略 workflowId 而推断服务端缺少归属。
- [官方 Workflow types](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflow.ts)：实际运行/步骤状态、attempt、requestId、truncated。
- [冻结桥 feature-contract](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/ext/codync-native/feature-contract.md)：全局读取、精确 action 白名单、accepted/Unknown 与 ACK 边界。没有新增原生导出或系统桥。
- [NSH v0.8.0 测试运行器](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/crates/nsh-cli/src/test.rs) 与 [隔离夹具 manifest](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-runs/nsh.json)：独立 `dependencies:{}`，不编译或装载应用 Rust 扩展。

## 本轮验证与视觉审查

| 调用 | 实际结果与边界 |
| --- | --- |
| [workflow-runs-1.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-1.log) | 11/11，25.9 秒。9 个分页/身份/迟到/动作状态用例，2 个实际 TSX 页面用例。模型查看三张真实渲染截图。日志提示新 Text.selectable 不受支持，随后移除；又收紧应用回执 target 元数据，因此这一批不是最终源码的全量重验。 |
| [workflow-run-receipts-1.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-run-receipts-1.log) | 新增专项 4/4，109 毫秒。实际 production store + 脚本 Session 证明原捕获目标不随调用方修改或新运行意图变化；旧 Unknown 只发一次且 ACK 为零；另外覆盖新 seam 的匹配受理、缺证据 Unknown、读取抢先于 preflight、重试与卸载重开。不是 native 执行。 |
| [workflow-runs-ui-2.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-ui-2.log) | 仅复核受影响的 2 个实际页面用例，2/2。20→30 条分页、原 stepId/approved、受理不改变等待审批状态、反向操作禁用、切工作流清详情、Unknown 跨卸载不重放均有结构化断言；不重跑前一批 9 个模型用例。unsupported selectable 警告消失。 |

共 15 个新命名用例各有通过证据，17 次用例执行；**没有一次最终源码的完整套件全量绿测**。本轮仅以上三次新目标验证，没有第四次，也没有运行旧 batch、统一 check、Remote 测试、线程列表或模型切换旧目标。

更新后的 [浅色运行详情](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-light.png)、[800×560 深色窄窗](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-dark-narrow.png)、[Unknown 封锁](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-runs-unknown.png) 已由模型逐张实际查看。所见标题、双列表、状态/回执、输入输出与 Unknown 红色提示可读，未观察到相互遮挡；窄窗详情正文位于真实滚动容器，下方步骤需要滚动，不声称同屏展示全部内容。其他旧回执与当前目标不匹配时的新增说明有专项数据断言，未另截该分支；错误/重试、长文本与所有运行状态没有完整视觉覆盖。

日志明确为 NSH/macOS 进程内原生绘制，WindowServer 返回空图。这是真实渲染截图，不是系统屏幕抓图通过或正式 App 同状态验收。首轮图保存 `-before-prop-cleanup` 副本，没有删除历史证据。夹具顶端控制栏与底部命令串是测试诊断，不是产品 UI。

## 交付状态与下一步条件

本轮 actual TSX 运行的是生产 Workflow 页面/新 controller，以及独立回执用例中的 production store；底层为脚本 FeatureClient/Session，无 Host、模型、账户、凭据、Keychain、SSH、Cloud 或系统 picker/clipboard 操作。native 改动/编译/测试均为零；没有打包。结构化 [证据索引](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-run-evidence.json) 保存源码/import 闭包、三次日志、截图和 index 哈希。

事实：官方/冻结字段充分支持本轮 on-demand 分页与动作；既有统一 check 第三次为 TSX 类型失败，Remote 第三次为 WouldBlock/析构 panic，线程列表第三次虽 6/6 但后续窄标题修正没有复验。本轮没有解除或重试这些目标。剩余假设：当前完整 TSX 可通过统一类型检查、新冻结 native 可构建且真实 Host 行为符合已读源码。真实验证还需要已熔断方向获得合规的根因处置与验收条件，以及合法隔离 Host。不能换工具、filter、入口、线程做等价第四次。

两条不同的后续方向仍可区分：继续做有契约的独立 TSX 功能（例如 Routine webhook 的明确交互或 Workflow 画布能力）；或由主会话先协调旧编译/Remote 熔断的根因处置，再安排真正的集成构建与隔离 Host 验收。Workflow 实时更新还没有已接纳的事件/revision seam，本轮保持显式刷新，没有假装已接通 live push。整个客户端仍未达到完整可用交付。

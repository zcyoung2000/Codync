# Workflow 节点宽度与消息上下文语义，2026-12-07

本阶段实际补齐工作流节点宽度编辑，并复核“从消息创建线程”的文本上下文语义。它仍是 TSX 重写的一项增量，整个客户端没有达到可用交付或完整功能对齐。分支保持 `codync/nsh-tsx`，无 commit、push、merge、正常 index 写入或后台遗留程序；没有重复清理旧 Rust，没有修改桥线程独占源码、官方源码、全局配置或生产数据。

## 消息文本与官方引用的区别

只读核对 [官方 ThreadStart](</Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/chat/ThreadStart.tsx>) 和 [官方 Host bots API](</Users/Henry/code/Codync/official-electron/host/src/api/bots.rs>)：线程创建接收普通任务 `text`，官方完整交互还支持 setup 和附件；它没有在创建时接收原消息引用字段。同一聊天中的引用回复通过 `send.replyTo` 和 entry 元数据建立关系。

当前冻结 [Session 契约](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/ext/codync-native/contract.md>) 的 `startThread` 只有 `{botId,generation,text}`。[聊天 adapter](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/conversation.ts>) 将 `{id,text}` JSON 放入任务正文。这是应用文本约定，**没有 Host 原生引用绑定，也没有 Bot 理解该约定的验证**。原消息身份/版本复核仅证明提交前文本仍对应已加载消息，创建成功回执仅证明原线程请求的分类结果，不证明语义理解。

现有 [对话框](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/chat/ChatPage.tsx>) 称其为“作为新线程任务上下文发送”，没有声称 Host 原生绑定或已验证 Bot 理解。本阶段不修改这个已到三次预算的 UI，不重跑引用线程测试。[ADAPTER.md](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/chat/ADAPTER.md>) 补明上述区别；不会把线程 setup/附件的契约缺口用 JSON 正文代替。

没有采纳上次摘要建议的前进/后退控件：用户此前明确要求删除，它不是本轮待补功能。

## 实际功能

[WorkflowsPage.tsx](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/WorkflowsPage.tsx>) 现在显示选中节点宽度草稿，显式“应用节点宽度”写入现有 graph 草稿，随后使用既有 `saveWorkflowGraph` 和原 baseRevision 保存。不新增 Host 方法或 Rust 桥，不自动保存/运行。节点与连线起点按实际存储宽度绘制，画布可滚动范围随宽度扩展。

[node-size.ts](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/workflows/node-size.ts>) 依据 [官方 workflow.ts](</Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/workflows/workflow.ts>)：trigger 编辑范围 240–480、condition 260–560、note 160–480、其余 200–640。有限数值的现有存储尺寸保持原样显示，编辑边界不会擅自钳制已存在的 canonical 值。非法草稿不应用，锁定/只读/script 图拒绝宽度修改，撤销、重做、节点/工作流切换同步输入草稿。

源码复核发现首版只写 width 会缺少 [官方 Host Size](</Users/Henry/code/Codync/official-electron/host/src/workflows/model.rs>) 必填的 height，已经修正。现有 height 保留；首次尺寸使用官方该节点默认 height。这里只补齐 wire 结构，普通卡片仍按内容自动排高，没有把“保存 height”冒充高度编辑/拖动缩放。原字段、位置、连线、其他节点不被尺寸编辑覆盖。

## 验证记录与熔断

这是新增节点尺寸功能，区别于已停止的统一类型检查、Remote 测试、线程列表、引用线程、Workflow 运行记录目标。没有重跑这些旧目标。宽度方向把启动前失败也计入，总共三次，不能再通过换目录、filter、参数或名称做第四次：

| 调用 | 实际结果 |
| --- | --- |
| 1 | 隔离 HOME 缺默认 rustup 工具链，构建准备退出 1，测试执行 0；没有更改 rustup 全局配置。 |
| 2 | 指向已有 RUSTUP_HOME/CARGO_HOME 后，根 app 原型实际用例 1/1。NSH 自动构建四个 Rust crate 和 macOS development host。这不能表述为零 native 构建，也不等于统一 check、Remote 测试或真实 Session 行为通过。 |
| 3 | 改用独立 `dependencies:{}` app，收紧 Host Size 夹具，四项新用例 4/4，20.3 秒，退出 0；没有构建应用 Rust 扩展。保留 [原始日志](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-node-width-3.log>)。 |

第三次的 [实际生产页测试](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-node-size/NodeWidth.test.tsx>) 覆盖编辑/显示边界区别、原高度与必填 Size、撤销/重做、切换节点、原字段/边保留、非法草稿、锁定/只读/script 禁用和原 baseRevision。底层是 [脚本 FeatureClient](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/workflow-node-size/App.tsx>)；没有 native Session、Host、账户、Keychain、模型或网络操作。夹具保存会拒绝任何缺宽或高的 Size，避免再把过宽松 fake 当作真实协议证明。

模型实际查看 [最终浅色截图](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-node-width-final.png>) 和 [深色默认尺寸截图](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-node-width-dark-narrow.png>)，新宽度输入、范围说明、应用按钮及节点正文可读，无观察到的新控件相互遮挡。画布中右侧 Locked 节点位于水平可滚动内容外侧，部分不可见，不能据此称所有节点同屏可见。

**窄窗未通过视觉验收**：第二张文件名虽含 narrow，实际两张都是 2800×1800 像素，即显式 Window 默认 1400×900 的 2x 渲染；`open` 的名义 800×560 没有覆盖显式窗口初值。后续测试已补 `app.setViewport(800,560)`，但没有执行第四次，所以这一分支及最终测试文件没有全量绿测声明。产品功能源码在第三次以后未变。截图是 NSH/macOS 进程内真实绘制，日志仍报告 WindowServer 返回空图，不能称系统实拍或正式 App 验收。

首版 [原型截图](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/workflow-node-width.png>) 和 [原型用例](</Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/domains/WorkflowSize.test.tsx>) 仍保留。原型用例后来加入 height 断言，未复验；它不是替代第三次的额外通过记录。第一次和第二次 stdout 未落原始日志，本表来自本轮工具回执，不能称其为可重放的原始日志。

## 剩余项与可行路径

已证事实：现有官方 graph 与冻结 action 契约足以支持本轮本地宽度编辑；不需要等待 native 交付。TSX/QuickJS/macOS 生产页和脚本边界已经执行，真实 Host 请求和语义未执行。Rust 范围仍是既有 native/runtime；本轮生产 Rust 改动为零。Remote 保持 unavailable，没有实例化、configure 或 start；没有查询/催促/打断桥线程。

剩余假设：完整 TSX 在修正后能通过统一类型检查；当前冻结 native 与真实 Host 可共同构建运行；真实 Host 接受最终 graph 并按官方源码保存。这些不由本阶段 fixture 证明。窄窗检查还需要合法的后续验收条件，不能借其他页面测试补跑本目标。

仍未完成的独立官方功能包括画布平移/缩放/适配、小地图、多节点框选、直接拖动连线、绘制/节点复制（系统剪贴板旧方向仍冻结）；它们不能称已阻断或已实现。线程创建的 setup/附件、agent/login/folder/worktree 与 transcript 分页需要更完整原生 seam。Connector 源配置/OAuth、Routine webhook 仍等桥线程冻结交付；不查询其进度。文件系统保存、Remote 账户/SSH/Cloud 激活、实时调用/屏幕控制、打包与真实 Host 集成仍依赖准确契约和未熔断的授权验证条件。

两条实质不同的继续路径：一是以官方画布 camera/selection 规则为依据实现其余纯 TSX 功能，独立记录目标和预算，不用它们重跑本次宽度验收；二是收到桥线程的 Connector/OAuth/webhook 冻结材料后，按准确前置和文件 hash 审入/接线。完整客户端验收还须先由主会话处理既有编译/Remote 熔断的具体根因和合法验证条件，不能仅因用户说“继续”而重置计数。

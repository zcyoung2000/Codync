# Remote TSX 状态与回执适配准备，2026-12-07

已实现独立 TSX 契约、生命周期状态机与可注入 adapter，未接入产品。当前 Remote 页面仍使用 unavailableRemote；没有 RemoteSession import/构造、配置、startRemote、callback listener 或自动 poll。没有应用 native 补丁，也没有改桥独占源码、页面视觉、正常 index 或任何账号/网络状态。

本轮沿用已经完成的 [冻结交付静态审查](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/docs/nsh-tsx-remote-review-20261207.md)，不重跑五阶段审计。没有运行编译、Clippy、TypeScript、QuickJS、Remote 或 UI 测试。下文的行为是已写源码与用例所规定的行为，尚无本轮运行通过证据。

## 修改

- [session-contract.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/remote/session-contract.ts) 定义应用生命周期、保留回执、受限原生端口与 RemoteSessionClient。原 RemoteClient 保持兼容，新增契约没有给页面暴露任意 IO 路由。端口只含 poll/readRemote/mutateRemote/acknowledge，不含构造、配置、启动或账户配置字段。
- [remote-state.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/remote-state.ts) 实现不依赖 NSH/原生模块的内存状态机；核对 poll、receipt、completion 身份与形状，并保留原 scope/id/action/outcome/nextScope。没有保存动作 body、标签、用户 key、登录 URL、nonce 或配对能力。
- [remote-session.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/remote-session.ts) 用 v0.8.0 signal/batch 暴露 tracked scope、revision、生命周期。只接受显式注入的端口，不导入 codync-native，不创建原生对象，不安装 listener/timer；创建 adapter 本身也不 poll。同一端口 WeakMap 复用同一 adapter，stop 后不能靠重新绑定该端口重开或清 Unknown。
- [session-state.test.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/remote/session-state.test.ts) 新写 17 项结构化用例；全为脚本端口/内存模型，没有原生 import、真实登录、URL listener 或网络。执行数为 0。

## 生命周期

| phase | 应用含义 |
| --- | --- |
| unobserved | 还没有显式取得首个 poll；不声称已初始化 |
| notStarted | 原生尚未激活；configured 可为 false 或 true |
| starting | 原生 active 且 starting；没有把 worker 激活当 ready |
| ready | 有有效独立 scope，且没有 pending/Unknown/封锁 |
| pending | 已有本地在途请求、queued/dispatched 回执或原生 reservation；不可再次 mutation |
| transitioning | 身份动作已在本地保守隔离旧投影，原完成结果尚未核实 |
| unknownLocked | 本地不确定请求或保留的 Unknown；不因普通刷新、scope 更换、回执列表缺项而解锁 |
| blocked | active 但无可用 scope、其他封锁，或本机保留上限已满；不猜成“正在启动” |
| failed | 原生初始化 error、格式/身份矛盾或不允许的版本回退；不回显原始错误正文 |
| closed | adapter stop 或原生 closed；旧回执与未决状态仍保留，不能恢复 ready |

phase 不是新增原生字段，而是对冻结 poll 与应用本地保留证据的分类。闭合/不确定等情况可以同时带 error/receipts；例如 closed 不会删除 Unknown。对没有明确原因的 null scope 只标 blocked，不编造 sealed 原因或恢复能力。

## 身份与读取隔离

只有冻结 ledger 中 changes_identity 的 finishSignIn/signOut/deleteAccount 会建立身份 barrier。输入本地可接受后、调用注入端口前，应用先同步把公开 scope 置 null 并增加本地 epoch；端口返回 Promise 后立即同步读取 cache-only poll，不等定时轮询。barrier 未解决时，即使缓存还显示旧 scope 也不恢复旧投影。

已验证的 notSent/failed/succeeded 终态可以结束本地 barrier，再从原生 poll 取得实际 scope。新 scope 从来不由 TSX 生成，也不由 completion.nextScope 强行赋值。带 nextScope 的完成仅允许准确原 scope、有效 id、身份动作和 succeeded；结果保留原 scope。普通迟到 read 必须同时匹配捕获 scope 和本地 epoch，故“原身份动作拒绝后恢复同一 UUID”也不会接受此前读取。旧 scope 完成不会改写新账户投影。

一个源码边界是原生 publish 会在 public scope 失效后重置 revision；身份动作未改变身份而恢复同一 UUID 时也可能发生。状态机只在本地身份 barrier 的受限窗口允许该 UUID 的 revision 重置，并依靠新 epoch 拒绝旧读取。其他同 scope revision 倒退会停止接纳；read 自身不增加原生 revision。

读取路径仍是冻结的四种支持项 overview/receipt/joinPreview/leavePreview；sshConfig 和 SSH mutation 在适配层直接拒绝。overview/preview 进行 JSON 预算和形状核对，但没有重写整套 native 投影 schema；现有 feature controller 继续核对目标/版本/失效预览。跨 scope receipt read 使用当前授权 outer scope，并按本地已有回执的原 scope/id/action 核验 inner result，不把 outer scope 当原操作身份。

## 回执消费与 ACK

保留元数据的状态流为 retained → 显式 consumeReceipt → consumed → 显式 acknowledgeReceipt → pending ACK → 确切 ACK 后移除本机保留项。应用消费方必须在记录/交付结果之后再调用 consumeReceipt；mutate、刷新、切页、停止及 receipt read 都不会自动消费或 ACK。纯本地 id=""/notSent 没有 durable 回执，不造 ACK。

ACK 使用冻结的 `{expectedScope: 当前有效 scope, originalScope: 原操作 scope, receiptId}`，只允许 succeeded/failed/notSent。响应必须精确为对应授权 scope 的 `{scope,value:{acknowledged:true}}`。迟到 ACK 只结束其已消费原回执的元数据生命周期，不设置 scope、不更新新投影，也不重发原动作。

ACK 拒绝、断连、格式不符或结果不确定时保留 terminal 证据并标 unconfirmed；不把 ACK 失败降格成原动作 Unknown/失败，不自动重试 ACK。poll 缺少该回执也不宣称 ACK 成功。pending、Unknown 和未消费 terminal 均不能 ACK。仅经当前实例原 Promise 取得的准确 id，或已有 durable receipt 的严格关联，才可核对原请求；不靠“只有一条回执”、同 scope/action、时间或普通投影变化配对。

本机最多保留 64 项元数据（原生 durable 上限 32，额外余量用于保守保留未确认消费/跨 scope 状态）。不会为容量丢弃 pending/Unknown；达到上限停止新 mutation。原生列表遗漏不删除本机回执。原生已明确 Unknown 的回执不能被假设存在的 generic reconciliation 改成终态；若出现与冻结不可变终态冲突的证据，适配层隔离并报契约不一致。

## 明确依赖与剩余缺口

1. 当前产品没有 RemoteSession 导出。真正绑定必须先由 owner 审入父 Remote 候选及初始化增量，不能只套七路径补丁；本轮没有代做此操作。
2. 当前 mutation 接口只在异步完成/不确定结果返回 id，没有同步 admission request-id。若调用丢失且完全拿不到 id，本地只保留匿名 Unknown，不能证明某条 poll 回执就是它。需要桥明确的可证明关联/恢复契约后才能解除；没有添加假的 requestId 参数或按 action 猜配。
3. 原生 scope=null 的 sealed/不确定身份没有可授权的 receipt read/ACK scope，且 generic Unknown reconciliation 未实现。本地能保留和展示安全元数据，不能恢复身份或操作。
4. ACK 没有独立幂等结果查询/证明缺项原因的契约。unconfirmed ACK 因而保留，不以列表消失代替确认，也不提供无依据重试。需要桥给出精确恢复证据再补转换。
5. 应用级消费方、原生实例所有权、显式配置/激活开关、定时 poll、callback listener、结果存储和关闭顺序都尚未接入；旧 RemoteController 不会自动调用新 consume/ACK。实例必须由 app 持有，不能每页包装成新端口。adapter.stop 仅停止本地消费者；未来 owner 仍须按 unsubscribe → stop polling/adapter → native.close → native.dispose 关闭原生。
6. 本轮不修改视觉页。现有页面 null-scope 的初始化文案尚未消费新 lifecycle；入口禁用文案保留，不声称生命周期 UI 已完成。SSH、QR、浏览器流程跨进程恢复也没有因此实现。

桥已交付冻结的配置测试隔离补充，静态复核结果见下节。没有读取其活动树或使用未冻结新接口；该补充未改变生产契约，无需修改现有 TSX 状态逻辑。

## 配置测试隔离补充与契约核对

已读取 [补充 HANDOFF](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-test-isolation-delivery/HANDOFF.md)、[manifest](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-test-isolation-delivery/manifest.json) 与两路径补丁。独立核得补丁 SHA256 为 `798de3796a2606acd61d8703bdcbe1789d0ce30be48e7fa2e3c840920c15e9cb`，基线 `0f4e90f128685b11f3cd37175c16fd4aa9b4d7c9`、终态 `51f9000396a973d2604536bc739ffc7dfdcc9935`。从冻结 Git 对象读取两路径，前后文件 hash 均与 manifest 一致；configuration.rs 的 `#[cfg(test)]` 前缀逐字相同。没有重建五阶段依赖、应用补丁或改 native。

补丁新增合法公开配置的接受正例；六个负例各从有效基准重新 clone，只改一个条件并断言拒绝分支，静态上已消除共同错误 key 遮蔽。这里只确认源码设计：没有执行 Configuration::parse 或任何测试。桥报告的离线应用一致、66 个未改输入与 fmt/diff 结果保留为桥方证据，本轮未重跑，也不计入运行通过项。

补充说明确认现有适配所依赖的边界：

- 身份动作 admission 成功后，桥在返回 Pending 前同步失效旧 scope/overview；TSX 在端口调用前先建立保守 barrier，调用后、等待 Promise 前同步 poll。没有等待轮询间隔才失效旧身份。
- mutation 完成与保留回执沿用原 scope/id；receipt read 外层使用当前授权 scope。现有适配保留二者区别，不以新投影代替原操作证据。
- ACK 使用当前 expectedScope 与原 originalScope/receiptId，仅可消费 succeeded/failed/notSent；queued/dispatched/unknown 不能 ACK。现有 consume → ACK 转换保留该限制，ACK 不确定不重放原动作。
- 桥没有同步 admission request-ID，也没有 generic Unknown reconciliation。匿名不确定请求不能凭同 action/唯一回执配对；sealed scope=null 不具备可授权的 read/ACK；一次性登录/配对能力不能从安全回执恢复。现有逻辑继续封锁，不因刷新或列表缺项宣称恢复。

本次仅更新交付记录，17 项 TSX 用例仍未执行，Remote 入口仍禁用。没有新增实例、配置、startRemote、listener、timer 或页面修改。独立静态记录见 [remote-test-isolation-static-20261207.json](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/remote-test-isolation-static-20261207.json)。

## 静态依据与下一次真正验收条件

协议依据是 [冻结初始化 snapshot](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/remote-initialization.snapshot.md)、已经审过的最终 tree `0f4e90f128685b11f3cd37175c16fd4aa9b4d7c9` 中 extension remote_session、bridge admission/publish、ledger Receipt/Action/Outcome/acknowledge，以及 [初始化 patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/native-remote-initialization.increment.patch)。本轮只读取这些冻结对象的必要段落，没有重建或应用。

官方响应式接口依据是实际生成的 [NSH v0.8.0 声明](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/.nsh/types/nsh/index.d.ts) 中 signal、batch；不假设 React/DOM 生命周期。当前产品入口与 unavailableRemote 仍未引用新 adapter。

下一次验收先需要明确获准的验证路径，不能把新文件、改工具或过滤器当统一 check/Remote runtime 的第四次。届时需验证这 17 个新 TSX 状态/协议用例、严格类型接线、同步 admission 与 epoch、old-scope receipt/ACK、关闭和真实 QuickJS Promise 行为；这些用例都还没有执行。原生配置/生命周期/Remote 运行验收仍由其停止条件约束，旧候选 9/9 不验证这些新代码。只有未来真实改页面后才另做结构化交互及真实截图的模型视觉审查，本轮没有视觉验收结论。

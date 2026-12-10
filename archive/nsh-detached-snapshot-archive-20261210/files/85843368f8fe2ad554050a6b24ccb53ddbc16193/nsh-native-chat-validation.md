# Bot / 聊天：本地交互、群聊路由与本批验证

**2026-12-06 UI 证据分层更正（C 只读诊断）：**以下是不同阶段的故障，不能归为同一根因，也没有证据认定系统权限拒绝。C 旧 worktree 缺 `crypto.rs` 的编译失败未进入 UI；其防写探针未调用 `sandbox-exec` 是另一问题。[设置场景日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-settings-scene-final.log)明确记录 development host 已构建完成（15m41s），之后无测试输出；历史“卡住 UI 构建”措辞不能作为具体卡在编译、启动、连接或调度的结论。SSE recovery 包标识由[签名日志](/Users/Henry/code/Codync/.nsh/validation-native/package-verify-sse-recovery-20261206.log)确认为 `dev.codync.desktop.nsh.sserecovery`，[20 秒离线启动](/Users/Henry/code/Codync/.nsh/validation-native/launch-sse-recovery-20261206-summary.log)只证明进程存活；[旧窗口报告](/Users/Henry/code/Codync/.nsh/validation-interactions/package-window-report.json)的 12/4 PID60375/window164638 不能套用于它。12/5 NormalScene 开发宿主 1200×800 通过不涵盖窄窗或最新产品包；[原生渲染日志](/Users/Henry/code/Codync/.nsh/validation-native/visual-native-final.log)同时出现 WindowServer blank 与进程内绘制回退，PNG/测试通过不等于 WindowServer 采集成功。外部 `No content produced` 缺少权限错误码及完整采集宿主身份，不能推断权限被拒；NSH `app.accessibility()` 为测试协议内场景树，不等同外部 macOS AX。后续证据须分别记录 build/host/fixture/内部树/外部 AX/截图后端与错误，并绑定源码、执行文件、包/PID/窗口及采集进程身份；只有证实缺授权后才请求用户处理。此次仅核对既有日志、补充本记录，没有运行 UI、截图、AX 或安全探针；熔断计数及未验收边界不变，C 后续测试侧补丁尚未收到/集成。

**2026-12-06 核心聊天真实 Runtime / Host / 确定 ACP：一次有界完整实测通过。**旧证据已覆盖受控 ACP 与原生测试，但不等于本次公开 Runtime 入口、精确流式观察、停止和新进程重启历史链；UI/HostFlow/WindowServer/AX 既有熔断保持。评估 A：公开 Runtime + 真实隔离 Host + 独立 ACP 进程；B：仅 HTTP 协议并明确降级。本轮选择 A，无 HTTP-only 降级、无 Runtime 内注入回复。HEAD `e8d854a557babc74d00760ddf9f336c1b9678c96` 加 24 文件 dirty [基线](/Users/Henry/code/Codync/.nsh/parallel-baseline/chat-runtime-host-baseline-20261206.patch) SHA-256 `4802ff0be0be7f50c5c6fcbf55afe01926a035c758582de6cd96aebd7166684b`，[manifest](/Users/Henry/code/Codync/.nsh/parallel-baseline/chat-runtime-host-manifest-20261206.txt)，在真实 detached [worktree](/Users/Henry/code/Codync/.nsh/worktrees/chat-runtime-host-20261206) 完成后逐字一致整合至 `nsh-rewrite`，没有提交或推送。

复用已有隔离 Host 生命周期、Token/监听 PID 身份校验、tracked 回执与透明 HTTP 观察器；新增 [Rust 聊天 probe](/Users/Henry/code/Codync/nshm/examples/chat_runtime_host.rs) / [有界驱动](/Users/Henry/code/Codync/tools/chat-runtime-host-qa.py)。仅在已有 ACP agent 明确开启隔离 gate 时添加同步屏障：Host 启动独立 `controlled-qa-fixture v1` 进程 **42069**，发送每块后等待 Runtime 已观察的文件信号，停止轮不放行 final 而等待真实 ACP cancel；25 秒 gate、30 秒状态等待、100 秒 Runtime 子进程上限均明确失败，不靠固定 sleep 推测顺序。透明观察器仅记录/转发真实 SSE，未生成响应。两份参考输入仍为 hash 对齐后的独立只读副本，无主 `official-electron` 写入。

实测 Host **2.57.2**；唯一 Bot `90f733de-f249-49f9-8f58-1b25be4abad0`、运行 UUID `4ba7b1f1-39a8-4152-9aa0-81e26f372ca2`。write Runtime tracked 创建 **ID 1**；公开 `Runtime::send` 两次 **send ID 1/2** 均成功并读回精确用户消息。每轮同一 assistant entry 均出现 **2 个不同 partial 版本**，Runtime trace 与原始 Host SSE 逐项吻合；第一轮该 entry 转 final 且 response 为 `replied`，重新选择同一 Bot 后用户/assistant 历史投影（`id/botId/seq/kind/text/final`）精确一致。第二轮 seq 大于新 user 的流式条目不会被旧 final 误完成；tracked stop **ID 2** 结果 `Succeeded`、Runtime 为 `stopped`、Host 发布新 notice `stopReason:cancelled`、ACP 日志确认 cancel，未产生第二轮 final。

停止并重启自有 Host，PID **41960 → 42180**，hostId/computerId/version 保持一致；新 Runtime 选择同一 Bot，精确恢复 **2 条 user + 1 条已完成 assistant**，停止轮未完成 partial 不冒充 final。新 Runtime tracked 删除 **ID 1** 成功并确认 roster 不再有该 Bot；创建/stop/删除均消费对应目标回执并 ACK 至移除，ID 必须连同 Runtime phase/操作类型解释。所有记录的真实 HTTP 状态均 **200**。finally 停止 Host/观察器，独立复核两个 Host PID、ACP PID 及两个测试监听端口均无存活；隔离 HOME `.nsh/worktrees/chat-runtime-host-20261206/.nsh/validation-native/home-mrwa5795` 保留，不导出 Token/数据库。

证据：[机器结果/消息与标识](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/acceptance-summary.json)、[Runtime 原始发送/流式/停止](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/runtime-write.jsonl)、[新 Runtime 重启历史/删除](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/runtime-read-delete.jsonl)、[真实 Host SSE](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/sse-entries.jsonl)、[独立 ACP 日志](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/acp-wire.jsonl)、[HTTP 状态](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/http-observer.jsonl)、[执行](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/execution.log)、[定向编译/严格 Clippy/fmt](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/static-check.log)、[清理证明](/Users/Henry/code/Codync/.nsh/validation-native/chat-runtime-host-20261206/teardown-verification.json)。无新产品缺陷需要修复；仅测试/驱动/记录增量，产品源与旧包不变，不重打包。该专项是确定性 ACP 客户端 Runtime/Host 发送、流式、停止与持久化验收，**不是**付费真实模型、原生 UI/视觉或最新独立 `.app` 联网聊天验收；permission 仍未确认且未重试，任何熔断原生流程均未运行。

**2026-12-06 真实 Runtime / 隔离 Host 持久化数据链：通过一次完整有界实测。**先只读核对已安装 `codync-host 2.57.2`、旧 API 报告及 `Runtime` 公开入口；原 HostFlow/UI、WindowServer/AX 熔断不变。已证事实是旧 8/8 只覆盖内存驱动，旧 HTTP 报告不含 Runtime 回执；剩余假设是 Runtime 消费及重启 SSE 能否精确恢复配置。评估 A：真实 Runtime + 独立 Host；B：只做真实 HTTP 协议并明确降级。本轮选择 A，未启动原生 UI、截图或模型，也没有降级为 HTTP 直调验收。

基于 HEAD `e8d854a557babc74d00760ddf9f336c1b9678c96` 与 22 文件安全 dirty 快照，在真实 detached [worktree](/Users/Henry/code/Codync/.nsh/worktrees/bot-runtime-host-20261206) 实施；[基线](/Users/Henry/code/Codync/.nsh/parallel-baseline/bot-runtime-host-baseline-20261206.patch) SHA-256 `654b8234c1ef170d450eb3dc80cac201e5877bda05aa30d2117de44b4e667794`，[manifest](/Users/Henry/code/Codync/.nsh/parallel-baseline/bot-runtime-host-manifest-20261206.txt)。复用原独立驱动的隔离环境校验、Host 生命周期和 JSON 夹具，新增 [Rust Runtime probe](/Users/Henry/code/Codync/nshm/examples/bot_persistence_runtime.rs) 与 [有界驱动](/Users/Henry/code/Codync/tools/bot-runtime-host-qa.py)，逐字一致整合至 `nsh-rewrite`。两个参考输入仅为校验 hash 后去写位的独立副本，无链接、无主参考源写入。fresh Host 自行生成的随机 64 hex Token 经 mode0600 校验后仅在测试子进程环境显式传给 Runtime；没有读取生产 Token/Keychain，Token 和数据库未导出。

唯一测试 Bot 为 `d1feff6f-42f4-4181-b747-59b95588b5e3`（名称带本次随机 UUID、`custom` + `/usr/bin/false`）。真实 `Runtime::try_tracked_api_action` 的 write 进程创建 ID **1**、更新 ID **2**；Host 重启后新 Runtime 进程删除 ID **1**，各自收到精确目标的 `Succeeded` 并 ACK 至移除（ID 仅在各 Runtime 实例内唯一）。所有对应真实 HTTP 状态 **200**，未重发 create/delete。`id/name/description/backend/command/mode/cwd/projects/pinned` 九字段均要求存在且非 null；更新只变名称/指令，其余精确保留，重启后新 Runtime 经真实 SSE 读回同 ID/九字段并逐值一致。Host 将 cwd 规范为本隔离 store 下 Bot workspace，projects 精确为请求 workspace 与 project；该规范化未用宽松断言掩盖。重启前后 hostId/computerId/version 相同，PID **75400 → 75523**；删除回执后 Runtime roster 确认该 Bot 不存在。finally 停止自有 Host 与观察器，随后 PID/端口复核无存活监听。隔离 HOME 保留于 worktree 的 `.nsh/validation-native/home-n8x3c3cn`，未执行目录清理。

证据：[机器结果/字段与回执映射](/Users/Henry/code/Codync/.nsh/validation-native/bot-runtime-host-20261206/acceptance-summary.json)、[write 原始 JSONL](/Users/Henry/code/Codync/.nsh/validation-native/bot-runtime-host-20261206/runtime-write.jsonl)、[重连/删除原始 JSONL](/Users/Henry/code/Codync/.nsh/validation-native/bot-runtime-host-20261206/runtime-read-delete.jsonl)、[真实 HTTP 状态](/Users/Henry/code/Codync/.nsh/validation-native/bot-runtime-host-20261206/http-observer.jsonl)、[执行日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-runtime-host-20261206/execution.log)、[编译/Clippy/fmt](/Users/Henry/code/Codync/.nsh/validation-native/bot-runtime-host-20261206/static-check.log)。透明 loopback 观察器仅转发真实 Host，负责保留失败 status/body（脱敏），不生成 Bot 回答或伪造事件；本次没有 API 失败，失败分支不计作实测通过。probe `cargo check`、严格 Clippy、workspace fmt check、Python 语法及差异检查通过。`permission` 未请求且回读仍 null，继续未确认，Agent `mode:auto` 独立计入精确回读。该结果证明真实 Runtime/Host 数据持久化链，**不证明**原生设置保存/取消/重开点击、视觉或模型聊天；未恢复任何熔断流程。产品/API 源码及旧 `.app`/ZIP 不变，不为测试增量重打包；无 commit/push。

**2026-12-06 BotPersistence 入口解耦：**已证事实是原 `tools/native-host-qa.py` 必须先通过 HostFlow（含消息/群聊/附件等），由其写入固定 Bot 设置后，才重启 Host 并调用 `BotPersistence.test.tsx`；后者本身未导入 HostFlow，但依赖其名称、指令与折叠状态。原生 HostFlow 累计三次失败已熔断，WindowServer/AX 旧失败仍保留，不能用新文件名或入口重跑。剩余假设是独立 Bot UI 阶段能否在该环境正常操作，当前无新运行证据。评估的两条不同路线为 A：独立 Bot 夹具/入口，静态隔离并验证编排；B：Runtime/Host 协议层受控数据契约，不声称 UI。本轮选择 A，没有重跑已到上限的真实 Host API QA 或任一原生 UI/截图流程。

修改在真实 detached [worktree](/Users/Henry/code/Codync/.nsh/worktrees/bot-persistence-entry-20261206) 完成后精确整合至 `nsh-rewrite`，基于 HEAD `e8d854a557babc74d00760ddf9f336c1b9678c96` 和 18 文件 dirty 快照；[基线补丁](/Users/Henry/code/Codync/.nsh/parallel-baseline/bot-persistence-entry-baseline-20261206.patch) SHA-256 `0ae5385eb8cfd55b7ee6b2d072443c8a6c5e09b0075051e809360060f9d1c24c`，[manifest](/Users/Henry/code/Codync/.nsh/parallel-baseline/bot-persistence-entry-manifest-20261206.txt)。只改测试/夹具/入口配置及本记录，产品 Rust 源与已交付包不变。共享旧驱动的最小边界仅删除“HostFlow 后重启并调用 BotPersistence”的分支，HostFlow 本身不改。新 [独立驱动](/Users/Henry/code/Codync/tools/bot-persistence-qa.py) 与 [共享 JSON 夹具](/Users/Henry/code/Codync/nsh-client/fixtures/bot-persistence.json) 自行创建唯一测试 Bot，不发消息、不上传附件、不配置 permission；[BotPersistence 场景](/Users/Henry/code/Codync/nsh-client/BotPersistence.test.tsx) 分为取消、新值保存/重开、Host 重启后读取三个明确过滤阶段，不依赖旧固定 Bot 或折叠结果。驱动在阶段间校验取消未改变 roster/目标持久字段、保存未误写其他字段、重启后同 ID/字段精确相等；仅清理本次创建的 Bot，后续阶段不越过失败。JUnit 必须恰有一条匹配且未失败/跳过的用例，防止 0 tests 被误报通过。默认及 `--plan` 都不启动任何 Host、UI、构建或读取凭据；`--run-ui` 是留给未来独立授权/环境恢复的显式动作，本轮禁止运行，不重置既有熔断计数。

实际已运行：独立 worktree 与整合后的 Python 编排契约各 **8/8**（是同组复核，不相加），覆盖默认无副作用、精确入口/过滤、受控阶段顺序与单 Bot 清理、取消误写拒绝、重启丢数据拒绝、阶段失败不重试及保留阶段状态、生产/非 loopback 环境拒绝、JUnit 零测试/错测试/跳过拒绝；[定向日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-persistence-entry-contract-final-20261206.log)、[整合日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-persistence-entry-integrated-20261206.log)。`nsh check nsh-client` **通过**（含 TS JSON 导入与 Rust 检查，没有运行原生宿主/测试），见 [类型检查日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-persistence-entry-typecheck-20261206.log)；差异检查通过。上述 ControlledHost 是内存测试替身，只验证验收驱动会拒绝错误数据与正确编排，不是 Host 数据库持久化或真实 UI 回调证明。真实取消/保存/重开/重启 UI 三阶段、实际 Host 数据重启、本轮截图与模型视觉全部 **未执行/未验收**。permission 2.57.2 回读仍未确认，不用允许 null 的断言计通过。无产品 UI 改动，不重新打包、不覆盖旧包；无 commit/push、生产配置/凭据或主 `official-electron` 改动。

**2026-12-06 B 交付再核对与线程撤回补齐：**两份 SSE 补丁已在上一批主线和 night P0 包中，本轮没有重复套用。补丁哈希仍分别为 `67f1df25…17eec2` / `3b5dc4d3…55a1b`；对各自真实交付树只读反向重建补丁前源码，SHA-256 精确匹配 `3b305a623f9ee082a4f9005a03be740cbf919469254e78196ff9674bbd17a85b` / `9938eae85f64a5844780bf2ac962f1f5a335778dcd1bdc263726a52bcabe79f7`。保留此前批准的跨 Bot/线程失败回滚，不采用 B 原补丁中丢弃旧选择的改动；没有整文件覆盖，API 回执/草稿实现保持不变。

本轮按删除边界复核发现：`threadEntry` 的 `removed:true` 原先直接被可见消息解析器忽略，已显示的撤回行不消失，历史回包还可将最后一行复活。官方参考源 `hub.rs::entry_event` 与 `api/bots.rs` 的 `unqueue(taskId)`、`agent/bot/steer.rs::unqueue` 表明这是协议允许的线程事件，但未据此宣称真实 Host 2.57.2 已复现。真实 `apply_event` 加 loopback 屏障的两条红测均实际失败（直接撤回与 HTTP 200 迟到恢复）；最小修复在选中线程收到撤回时移除该行，并只在该次加载期间暂存撤回 ID，成功合并/同线程失败回滚前过滤，终态释放，不在主 Trace 中混存线程数据。不同线程无 live 行时仍恢复原线程，旧线程内容不受目标撤回影响；不会把删至零行误判为需恢复已撤回目标消息。两项回归转绿，其中加载回归覆盖 HTTP 200/503 × 同线程/换线程四种情形；缺 Token 新测试确认不改变 Bot、线程、消息、响应跟踪或请求世代。另补强 HTTP history final 在当前 `thinking` 时不能假装完成、线程成功回包期间 final SSE 不改变主聊天响应的断言。证据：[红测](/Users/Henry/code/Codync/.nsh/validation-native/thread-tombstone-red-20261206.log)、[绿测及 Token 预检](/Users/Henry/code/Codync/.nsh/validation-native/thread-tombstone-green-20261206.log)。

更新后联合回归：`codync-nshm --lib` **46 passed / 1 ignored / 3 Host smoke filtered out**，客户端 Rust **63/63**（包含设置 **10/10** 与聊天 UI **7/7**）；原具名 select/ABA/SSE、回执准入与 Bot 草稿会话断言均实际执行。workspace fmt/check、严格 Clippy 及差异检查通过，见 [联合日志](/Users/Henry/code/Codync/.nsh/validation-native/sse-delivery-review-final-20261206.log)。仍无线程请求世代；直接并发的线程 A→B→A 不等同同步命令循环中的真实可达路径，本轮不将其标为已复现或已全面解决。没有重跑 HostFlow、UI、截图、Host smoke、模型或生产配置；结构化结果不是原生/联网验收。

**本批更新包：**[SSE recovery `.app`](</Users/Henry/code/Codync/.nsh/out-sse-recovery-20261206/Codync NSH (SSE recovery 2026-12-06).app>)、[arm64 ZIP](</Users/Henry/code/Codync/.nsh/out-sse-recovery-20261206/Codync NSH macOS arm64 SSE recovery 2026-12-06.zip>) 已独立构建，包含上述两份 SSE/history 修复、线程撤回/Token 回归及既有回执/草稿会话成果；没有覆盖旧 night P0 包。要求 Apple Silicon / macOS 14+；独立标识 `dev.codync.desktop.nsh.sserecovery`，ad-hoc 签名（未公证）。架构、严格签名、ZIP 完整性及六份源码打包前后哈希检查通过；新隔离 HOME 内离线存活 **20 秒**，随后 SIGTERM 并回收，不算界面或联网聊天验收。ZIP **14,883,049 字节**，SHA-256 `10e4af67add44138c5c5ed5b8a3bc120d95e98ee2a203cfb418a67bce0ee43dd`；执行文件 SHA-256 `c79e4d830674d5bc610fcab9df64e12cc18c8df17bea457f29ea1930029aadc0`。证据：[构建](/Users/Henry/code/Codync/.nsh/validation-native/package-sse-recovery-20261206.log)、[架构/签名/ZIP](/Users/Henry/code/Codync/.nsh/validation-native/package-verify-sse-recovery-20261206.log)、[隔离启动](/Users/Henry/code/Codync/.nsh/validation-native/launch-sse-recovery-20261206-summary.log)、[源码哈希](/Users/Henry/code/Codync/.nsh/validation-native/source-hashes-sse-recovery-20261206.txt)。构建器汇总仍有 1 条未展开 runner warning，项目严格 Clippy 已通过，未为查看该 warning 重跑打包。全部保留在 `nsh-rewrite` 未提交工作区，无 commit/push，无主参考源或生产配置修改。

**2026-12-06 夜间 P0 最终集成：**回执 128 槽准入/保留策略及设置编辑会话绑定已完成；新增公共 `Runtime::try_tracked_api_action` 测试证实容量满时不入队、旧终态不丢，命令队列关闭时生成 `NotSent` 并释放预留。设置轮询共用回调处理函数，具名测试覆盖同 Bot 重开后的迟到旧回执及当前提交后的新草稿。B 的两份独立历史补丁经逐 hunk 审查整合，没有整文件覆盖：同 Bot 主聊天重载保留实际 response 跟踪，历史成功或失败均以期间 SSE 为准合并，live tombstone 不复活删至空列表；单独 HTTP 历史 final 不算当前回复。**未接受 B 的跨 Bot 失败留在新 Bot/空消息策略**，保留原先完整回滚旧 Bot/线程/响应的契约和 Bot ID+请求世代守卫；从线程回主聊天失败也恢复原线程，但主聊天 live 只合并到 `messages`，不混入 `thread_messages`。线程历史失败时若已有目标 live 条目则保留该目标（同线程重载合并原记录，不同 Bot/线程不混入旧 transcript），没有 live 时仍回滚原线程。

独立 P1 补充：真实 `apply_event(botDeleted)` 在分页 HTTP 在途时触发，红测复现旧历史重新写回已删除 Bot 的消息列表；分页成功现在只应用于仍选中的原目标，专项红→绿 **1/1**。首次 `--exact` 筛选实际为 0 tests，日志保留且不计通过。最终结构化联合回归为 `codync-nshm --lib` **43 passed / 1 ignored / 3 host smoke filtered out**，客户端全部 Rust 单测 **63/63**（包含设置 **10/10**、聊天 UI **7/7** 和既有离线/重连/附件契约）；workspace `check`、严格 Clippy、fmt、`git diff --check` 全通过。证据：[最终联合日志](/Users/Henry/code/Codync/.nsh/validation-native/night-p0-final-20261206.log)、[分页删除红测](/Users/Henry/code/Codync/.nsh/validation-native/older-history-delete-race-red-targeted-20261206.log)、[分页删除绿测](/Users/Henry/code/Codync/.nsh/validation-native/older-history-delete-race-green-20261206.log)。本次联合回归没有重跑 Host smoke、HostFlow、原生 UI、模型或系统截图；更早的 `night-integrated-recheck` 曾执行既有隔离 smoke，不与本次结构化结果混算。

B 的原始 `select_bot` 补丁 SHA-256 `67f1df25bac66ef84a8749fc3b30322f906d6e709e18521a06110a2eb217eec2` 与 `load_thread` 补丁 `3b5dc4d388b681ae9df89dac69b1001389d1e22ad1421fb63cecbe439ad55a1b` 已收件并审查；上文“待回报”是过程状态，不再是当前状态。最终主线断言已按保留跨 Bot/线程回滚的决策调整，不能直接把 B 旧绿测当作本次主线通过。线程加载仍没有新请求世代，仅有当前目标匹配保护；不宣称线程 ABA 全覆盖。隔离 loopback/SSE 合约不证明真实 Host 同时出现 SSE 成功与 history 失败，且当前包联网聊天/模型回复、BotPersistence UI、权限 2.57.2 回读及本轮真实视觉仍未验收；旧截图未重用。

**独立交付：**[night P0 `.app`](</Users/Henry/code/Codync/.nsh/out-night-p0-20261206/Codync NSH (night P0 2026-12-06).app>)、[arm64 ZIP](</Users/Henry/code/Codync/.nsh/out-night-p0-20261206/Codync NSH macOS arm64 night P0 2026-12-06.zip>) 均存在且没有覆盖旧包。包要求 Apple Silicon / macOS 14+；独立标识 `dev.codync.desktop.nsh.nightp0`，ad-hoc 签名（非公证正式发行）。`file`/`lipo` 确认 arm64、`codesign --verify --deep --strict` 通过、ZIP 完整性通过。六个构建源码 hash 在打包前冻结、打包后全部对齐；新隔离 HOME 内离线存活 **20 秒**后 SIGTERM 并回收，不算 UI/联网聊天验收。ZIP **14,878,457 字节**，SHA-256 `cd5182eee1eeed9035901a8ee28971ec411e8b11021813098d94edacced6ae9b`；执行文件 SHA-256 `7b5cce50cbb42106de256437d70e911e8e9589d866f685d814be33b23916fa06`。证据：[构建](/Users/Henry/code/Codync/.nsh/validation-native/package-night-p0-20261206.log)、[架构/签名/ZIP](/Users/Henry/code/Codync/.nsh/validation-native/package-verify-night-p0-20261206.log)、[隔离启动](/Users/Henry/code/Codync/.nsh/validation-native/launch-night-p0-20261206-summary.log)、[源码哈希](/Users/Henry/code/Codync/.nsh/validation-native/source-hashes-night-p0-20261206.txt)。构建器汇总提示 runner 有 1 条未展开 warning；本轮源码 workspace 严格 Clippy 已通过，没有为展开该 warning 重跑打包。全部保留在 `nsh-rewrite` 未提交工作区，无 commit/push，无生产 Host/凭据操作。

**2026-12-06 夜间表单状态收口：**发现未知 `createBot` 结果后取消再新建时，表单会保留旧的 `unknown_create` 会话元数据，导致新草稿错误触发旧 Bot 核对提示。现在新建入口和空闲取消都会清除保存中、action ID、未知结果及提交草稿状态；提交中的取消仍保持禁用，不改变既有结果未知防重试语义。`chat_ui` 受影响结构单测 **7/7**、格式检查和 `git diff --check` 通过，证据见 [表单状态重置日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-form-session-reset-20261206.log)。本轮未重跑 HostFlow、原生 UI、截图或模型。

**2026-12-06 夜间联动复核与 SSE 线程失败竞态跟进：**保存回执/设置编辑会话的最终约束经源码核对：未 ACK 结果和活跃预留共用 128 槽；饱和时新 tracked API 操作同步拒绝、保留现有回执/活跃 ID且不发送请求，不淘汰未知 `createBot` 终态；同 Bot 设置重开会递增编辑会话代次，旧 action 回执只确认移除，不解锁或改写新会话。受影响复核为 `codync-nshm --lib` **36 passed / 1 ignored**、设置契约 **9/9**、聊天 UI 契约 **7/7**、workspace `check`、严格 Clippy、fmt 与 `git diff --check` 全通过；原始输出见 [本轮复核日志](/Users/Henry/code/Codync/.nsh/validation-native/night-integrated-recheck-20261206.log)。并行复核另确认一个独立可达候选：同 Bot 重载 thread 时历史失败会恢复先前 transcript，可能丢失等待期间 `threadEntry` SSE 新条目；尚待 B 在受控 `apply_event` 屏障测试红测实证，不将候选算作已修复/验收。已给 B 准备真实 worktree `/Users/Henry/code/Codync/.nsh/worktrees/night-sse-base-20261206`，基于 `e8d854a557babc74d00760ddf9f336c1b9678c96` 的 dirty baseline 补丁 SHA-256 `16d02ec540b2fee788750fefe4a9033cc6203db4cca33f2bdbd4acec2e8b0bd3`；两份 `official-electron` 构建参考文件仅为独立只读副本，不在源码补丁中，参考目录未改。B 的最小增量尚未回报/审查/合入。本批不重复打包；历史 `.app` 不含该待修复增量，不能代替新包。

**设置回执轮询链路契约补充：**将设置保存回执处理抽为与实际 350ms 轮询共用的 `process_settings_receipt`；测试旧提交晚到时同 Bot 新编辑会话保持原门闩/草稿，以及当前提交失败时释放门闩并明确保留未保存编辑。该处理链契约 **10/10**、客户端严格 Clippy、格式和差异检查通过，见 [回执回调验证日志](/Users/Henry/code/Codync/.nsh/validation-native/settings-receipt-callback-final-20261206.log)。这是稳定状态/回调函数级验证，不是原生 UI 自动化；本补充尚未重新打包。

**2026-12-06 夜间删除状态收口：**发现 `bot` tombstone 与 `botDeleted` 事件原先只清除 Bot 列表、主聊天和 Trace，可能残留已删除 Bot 的线程选择、线程消息及回复进行中状态。两条事件分支现在都会清除线程标题/状态、线程消息、响应 Bot/序号并恢复 `idle`。`codync-nshm` 删除相关结构回归及格式检查通过；共同过滤器实际执行 **9/9**，其中包含一个既有隔离 Host smoke（只使用隔离 HOME/Host），不计为 HostFlow 或 UI 闭环验收。证据见 [删除状态回归日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-deletion-state-20261206.log)。

**2026-12-06 夜间迟到发送回执收口：**受控 loopback 发送在途时注入选中 Bot 的真实 `apply_event(botDeleted)`，复现并覆盖 SSE 删除清空回复状态后、HTTP 成功回执迟到的竞态。`send_message` 现在只在目标仍是选中 Bot 且仍拥有当前 response 跟踪时，写入 thinking/failed 与发送提示；发送终态仍按请求 ID 保留，避免删除后出现无归属且不会结束的“思考中”。屏障回归 **1/1**、格式与差异检查通过，见 [发送与删除竞态日志](/Users/Henry/code/Codync/.nsh/validation-native/send-delete-race-20261206.log)。这是本地受控 API/SSE 状态契约，不是生产 Host 或原生 UI 验收。

**2026-12-06 夜间表单迟到结果收口：**Bot 表单保存期间输入仍可编辑；之前终态结果仅在草稿未变化时显示消息，因此成功回执可能让用户误以为编辑中的新值已保存。实际轮询回调现按匹配 action ID 与表单标签解析提交草稿；终态总是解锁该提交，若当前草稿不同则明确提示存在未保存改动。未知 create 仍要求核对列表后确认，且新开/取消表单会清空本地提交会话标记。`bot_settings` 结构契约 **9/9**、`chat_ui` **7/7**、格式和 `git diff --check` 通过，见 [表单回执绑定日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-form-receipt-draft-binding-20261206.log) 与[状态重置日志](/Users/Henry/code/Codync/.nsh/validation-native/bot-form-session-reset-20261206.log)。

**2026-12-06 回执容量与设置会话收口：**API 结果快照现最多保留 128 个未确认终态和在途槽位（共享同一上限），每个跟踪请求发出前预留槽位；终态将预留转为回执，ACK 释放容量。无人 ACK 时保留既有结果、不挤掉活跃 ID；容量耗尽通过 `try_tracked_api_action` 同步拒绝且不发送请求，并给出草稿保留提示。未采用过期淘汰；原 `api_action` 及 `tracked_api_action` 签名仍兼容，后者在拒绝时返回 0，客户端表单/设置已改用可判别的 `try_` 入口。没有新增请求体或凭据存储。Bot 设置改由编辑会话状态机绑定递增会话代次、action ID、目标 Bot 和提交时完整草稿；重开同一 Bot 会切断旧会话，旧回执仅 ACK、不解锁/改写新会话；当前会话中若提交后改了草稿，匹配终态只解除该请求门闩并标明现有改动未保存。确认权限提示使用提交时权限，不再读取全局“最近请求”值。最终受影响验证：`codync-nshm` 单元组 **29/29**、Bot 设置契约 **9/9**、workspace `check`、两目标 Clippy `-D warnings` 与 `cargo fmt --all -- --check` 均通过；真实输出见 [联合验证日志](/Users/Henry/code/Codync/.nsh/validation-native/action-receipt-settings-session-final-20261206.log)。

本批新建独立 [arm64 `.app`](</Users/Henry/code/Codync/nsh-client/.nsh/out-action-receipts-20261206/Codync NSH (action receipts 2026-12-06).app>) 与 [ZIP](</Users/Henry/code/Codync/nsh-client/.nsh/out-action-receipts-20261206/Codync NSH macOS arm64 action receipts 2026-12-06.zip>)，不覆盖既有包。Mach-O arm64、严格 ad-hoc 签名与 ZIP 完整性检查通过；隔离 HOME 离线启动存活 20 秒后按烟测停止。执行文件 SHA-256 `f6a659506012dbb5e0d0cef40ba0fd69b7a0e8bc5cd8ce37eccc81b01c0f4187`，ZIP SHA-256 `6eb4fa2bba6fa3265f79119c060363d5e2c5b8abac26b7fe9fe692b2fc07d7b7`。证据：[打包日志](/Users/Henry/code/Codync/.nsh/validation-native/package-action-receipts-20261206.log)、[签名/架构/ZIP 检查](/Users/Henry/code/Codync/.nsh/validation-native/package-verify-action-receipts-20261206.log)、[隔离启动结果](/Users/Henry/code/Codync/.nsh/validation-native/launch-action-receipts-20261206-summary.log)、[源码哈希](/Users/Henry/code/Codync/.nsh/validation-native/source-hashes-action-receipts-20261206.txt)。此批改变了 UI 状态与提示逻辑，未获得新真实渲染截图，因此视觉效果未重新验收；未运行 HostFlow、BotPersistence、真实 Host UI 闭环或模型请求，离线启动不证明联网聊天通过。

**2026-12-06 历史 ABA 与 Bot 回执集成包：**在上一条联合结构化回归通过后，以当前源码独立构建 [arm64 `.app`](</Users/Henry/code/Codync/nsh-client/.nsh/out-history-aba-20261206/Codync NSH (history ABA 2026-12-06).app>) 和 [ZIP](</Users/Henry/code/Codync/nsh-client/.nsh/out-history-aba-20261206/Codync NSH macOS arm64 history ABA 2026-12-06.zip>)；使用独立 bundle ID `dev.codync.desktop.nsh.historyaba`，没有覆盖既有包。Mach-O 为 arm64，严格 ad-hoc 签名验证通过；隔离 HOME 离线启动存活 20 秒后发 SIGTERM 结束。执行文件 SHA-256 `93dd5ccf98456aa5f3e3bb690270890d82014308a038954a0c8e6a298d7cc232`，ZIP SHA-256 `7df9924d931092bb93aa305c56e84200b411205f57c912dcb4fb5a899914bb45`。打包、签名/架构、启动及源码哈希证据分别见 `.nsh/validation-native/package-history-aba-20261206.log`、`package-verify-history-aba-20261206.log`、`launch-history-aba-20261206-summary.log`、`source-hashes-history-aba-20261206.txt`。离线进程存活不是 UI 视觉、Host CRUD、联网聊天或模型回复验收；本轮没有新截图，未跑 HostFlow、BotPersistence 或付费模型。历史世代仍只随新 Bot 选择递增，未由新选择触发的同 Bot thread/response 变更不在已覆盖竞态范围内。

**2026-12-06 历史 ABA 与 Bot 回执联合回归：**从隔离树补丁 `select-bot-history-aba-complete-v2.patch`（SHA-256 `52c390a129dd02e5aa5707cdbc4361998712aeebde77ab27b3458b3f6bdef9c0`）仅精确合入 `Snapshot.history_request_generation`、`select_bot_with_token` 的成功/失败世代守卫、延迟 loopback fixture 与三项历史并发测试；保留主线 API action receipt 与既有测试，没有整文件覆盖。A→B→A 的迟到失败回滚与迟到成功并入旧条目两缺陷已有 B 红测证据，合并后具名历史测试 **5/5** 通过，回执 **3/3**、Bot 设置契约 **8/8** 通过；`cargo fmt --all -- --check`、workspace `cargo check`、客户端 Clippy `-D warnings` 通过。联合命令真实输出见 [bot-history-action-integration-20261206.log](/Users/Henry/code/Codync/.nsh/validation-native/bot-history-action-integration-20261206.log)。当前 generation 只由新 Bot 选择递增；未触发新选择的同 Bot thread/response 更新仍不使旧历史请求失效，不宣称这类竞态已覆盖。未运行 HostFlow、BotPersistence、模型或原生 UI/视觉测试；本轮独立 arm64 包见紧邻交付记录。

**2026-12-06 Bot 保存结果归属与恢复：**`Runtime` 为新建 Bot、群聊表单和 Bot Settings 保存分配独立 action ID；结果按 ID、操作标签及目标 Bot 保留到客户端逐条确认，不再依赖可被其他 Host 操作覆盖的单个“最近结果”。Host token/请求客户端未就绪与请求未发出记为 `NotSent`；明确 4xx 拒绝记为 `Rejected`；传输/响应解析失败及 5xx 记为 `Unknown`。所有终态释放对应提交门闩，失败提示说明草稿保留；回执 ID 不匹配、设置目标 Bot 已切换或表单草稿已变化时，不改写当前草稿/提示。未知 create 会显示核对 Bot 列表的提醒；再次点创建需明确确认“列表中不存在”才重试，绝不自动重发。Host 的成功回执不会因缺少 permission 回读而把当前编辑值改回 `ask`。

本轮结构化验证：`cargo fmt --all -- --check`、`cargo check --workspace`、客户端 `clippy --all-targets -- -D warnings` 通过；NSH API 回执测试 **3/3**（预检未发送终态/多 ID 保留、传输断开结果未知、HTTP 400 明确拒绝）与 Bot 设置状态契约测试 **8/8** 通过。没有运行 HostFlow、BotPersistence、真实模型或隔离 Host 请求；这不是原生 UI 点击或 Host 闭环验收。保存状态和未知创建确认属于 UI 增量，但当前真实截图路径仍受此前 WindowServer/AX 阻断，本轮没有新视觉截图；因此不以旧图代替，也未基于本轮变化重建 `.app`/ZIP。此前独立交付包仍保留；permission 在 Host 2.57.2 的持久化兼容性继续未验收。

**2026-12-06 Bot 取消入口收尾：**新建/编辑 Bot（含群聊表单）与 Bot Settings 均增加显式取消。表单保存中禁用重复提交和取消，按 Host action result ID/label 解除门闩；空闲取消只清空当前页面的本地草稿/提示并返回聊天，不调用 `Runtime`/`createBot`/`updateBot`，不触碰所选 Bot、其他 Bot 或 `saved_drafts`。设置取消清空本地设置字段；重新打开时仍从当前 Bot 快照回填。单测覆盖空闲丢弃与提交中拒绝丢弃；这不是原生控件点击或 Host UI 闭环证据。

本轮 `cargo fmt --all -- --check`、隔离 `cargo check -p nsh-app-codync-nsh`、Bot 设置结构/载荷单测 **6/6**、表单取消状态单测 **1/1**、目标 crate `clippy --all-targets -- -D warnings` 均通过。首次 Clippy 指出表单函数参数过多，已用 `BotFormState` 收敛接口后全绿。证据见 `.nsh/validation-native/bot-cancel-verify-20261206.log`、`bot-settings-persistence-tests-20261206.log`。

独立新预览包 `.nsh/out-bot-cancel-20261206/Codync NSH.app` 与 ZIP 已生成，不覆盖前版；Mach-O arm64，`codesign --verify --deep --strict` 通过（ad-hoc），隔离 HOME 离线启动存活 20 秒后按烟测停止。执行文件 SHA-256 `163a61966b966cdb25cf290fea128694f7b3acb24a0ec80c4778bdb6af781e93`；ZIP SHA-256 `f807cc93740c25257c2c33b63160dda6716abc8bea1f978ead3916971811b3a8`。打包与启动记录见 `.nsh/validation-native/package-bot-cancel-20261206.log`、`launch-bot-cancel-20261206.log`。

视觉截图路径仍未解决：没有重用旧截图，也未重试卡住的 native UI build、HostFlow 或系统抓图。取消 UI 的真实点击、布局视觉、Host 保存/取消/删除交互及重启 UI 闭环仍未验收。`BotPersistence.test.tsx` 未执行；现有 `tools/native-host-qa.py` 会先跑已熔断的 HostFlow 再重启 Host 执行该测试，因此本轮不走该入口。既有隔离 Host API 报告已确认 create/update/restart readback/delete；这只证明 API 数据路径，不替代 UI 到 Host 的新闭环。下一步若无新的独立 UI 验收路径，保留此边界；不改名或换入口重跑同一已熔断目标。

**2026-12-06 历史失败恢复增量：**`nshm::select_bot` 现在在切换 Bot 前暂存当前会话；历史请求失败且期间仍选中目标 Bot 时，恢复原 Bot、线程、聊天/Trace 消息及响应状态，再更新 Host 离线状态并显示请求错误，避免失败切换清空会话。若请求期间已切换到另一 Bot，旧失败不回滚新选择、不覆盖新提示/在线状态。受控 loopback 503 回归通过（两包 Clippy `-D warnings`、格式检查、`nshm` 全库 23 passed / 1 ignored；并发失败专测所在组 21 passed / 4 filtered）；未调用模型。此修复不等于真实 Host UI 端到端验收。

**本轮开发包：**源码重建 [arm64 `.app`](</Users/Henry/code/Codync/nsh-client/.nsh/out-history-recovery-final-20261206/Codync NSH.app>) 及 [ZIP](</Users/Henry/code/Codync/nsh-client/.nsh/out-history-recovery-final-20261206/Codync NSH macOS arm64.zip>)；Mach-O arm64，ad-hoc 签名 `codesign --verify --deep --strict` 通过，隔离 HOME 离线启动到 20 秒烟测上限后按预期结束。执行文件 SHA-256 `9aa360b6d46c047965672377680ef24b2c4497daad8ec92f026adbb062966b55`；ZIP SHA-256 `a4c934ada8a6c10511bfd7e038318634ab9e44285001b90c08b573d8283fd3c6`。本地启动不证明联网聊天、Host CRUD 或模型回复通过；无公证/Developer ID。

**并行布局依赖状态：**布局 worktree `/Users/Henry/code/Codync/.nsh/worktrees/layout-525d522c-9f0d-4db2-9f2d-d2c099bcc871` 已收到共同基线 `e8d854a557babc74d00760ddf9f336c1b9678c96`、责任边界和只读依赖方案。该树缺少 `official-electron/host/src/remote/crypto.rs` 及远程向量 fixture；已明确只能通过指向主目录参考源的临时 symlink，并在进程级 sandbox 中禁止主 `official-electron` 写入后，才可恢复构建/视觉检查。当前尚无新的截图或布局通过结论，不把旧图计为本轮证据。

**本次产物视觉验收尝试（2026-12-06）：**当前包是在 `nsh-client/src/lib.rs` SHA-256 `5e3b6b516de6d148a3783bc50b954bd958e01d89fbc80ec4af8f2dbfa91a8da3`、`chat_ui.rs` SHA-256 `b76515086fb517699774c871d905fa8fbc823df1a016883e5635e3cec91e4a16` 未再变化时由源码重建，故可对应当前聊天源码。另在真实隔离 Host 2.57.2 中准备了两轮确定 ACP 历史（长双语 Markdown/代码，非模型），并启动该 `.app`；WindowServer 仅报告窗口边界 1080×721，读取该窗口时 AX surface unresolved 且系统截图失败。遵守不绕过系统抓图阻断的约束，未用旧图或 fixture 代替、未再试其他截图通道；因此**没有本轮截图或布局视觉验收**，也没有结构化确认该包已显示历史内容。测试 Bot 删除调用返回 HTTP 400，未重试；临时隔离 Host 已停止，隔离 HOME 保留供审计。普通聊天窄窗、长文本/代码和多行输入的真实产物端视觉检查仍未完成。

最新远程增量见 [回复/反应/Agent 文件/队列验收](nsh-remote-conversation-validation.md)：独立 Host 2.57.2、加密 Direct、同一 native surface 与确定 ACP；另回归前批附件/审批/模型。此页早期 Pi/本地群聊证据为历史，不能重复计为本批新通过。真实账号/Keychain/iPhone、生产 Relay、系统 picker/general clipboard 仍未验收。

**2026-12-05 收尾状态：**当前工作树增量通过 `cargo fmt`、workspace `check/clippy/test`（81 passed、3 ignored）、隔离 `nsh check`、App headless/native（各 6/6）、11 路由原生视觉测试及双语聊天 fixture（1/1，非模型）；最新聊天截图已视觉复核。arm64 `.app` 已重建、严格签名校验通过并在隔离 HOME 离线启动 20 秒。最后新增的群聊候选方向键/Escape Host 交互未验收、不计为可用证据；因累计熔断未重跑该 Host 键盘/路由专项。详见[窗口/账户收尾记录](nsh-window-chrome-account-validation.md)。

**2026-12-05/06 Bot 设置分层验收：**客户端保存载荷抽到 `nsh-client/src/bot_settings.rs`，覆盖空名称/JSON 校验、可选字段与未知字段策略、重复提交门闩、permission 与 Agent `mode` 分离；5 条单测通过。Host 2.57.2 隔离 API 实测创建、编辑、项目路径回读、重启读回和删除均通过，无模型请求/凭据；[机器报告](/Users/Henry/code/Codync/.nsh/validation-native/bot-settings-api-report.json)。后续只读核对确认客户端发的是顶层 `permission`，不是 `mode`；只读官方参考源码（Host 2.56.0）将 `permission` 定义为 `ask/auto` 的独立 `BotConfig` 字段，且 Bot 响应序列化整个配置、更新 patch 会合并并保存该字段，因此现有证据不支持“客户端字段名映射错误”或“参考协议中只读派生字段”。但本机 Host 2.57.2 的历史隔离 API 响应对 `ask/auto` 都是 `null`；同一隔离 QA 数据库保留的已删除测试 Bot 行中，`mode:auto` 存在而 `permission` 键缺失。原 QA 脚本的重启断言允许 `null` 且未记录重启后的 permission，故不能据此前“CRUD/restart success”声称 permission 持久化通过。结论限定为：该 2.57.2 运行实例未提供可确认的 permission 持久化/回读；只读证据不能区分此构建不支持、存储/序列化路径丢字段或版本实现差异。未重跑 Host/API；不改客户端或官方参考源码，不调整生产/全局配置。Agent `mode:auto` 与已有 `pinned` 等字段的回读/保留已确认。离线原生设置 UI 场景此前通过 1/1；[截图](/Users/Henry/code/Codync/.nsh/visual/native-bot-settings-current.png) 经模型视觉检查，无重叠/裁切，字段层级清楚；仅代表进程内渲染，不是 WindowServer 实拍。2026-12-06 再次运行该 UI 场景时，crate 构建完成后 macOS development host 链接耗时 15 分 41 秒，随后无测试输出；已中断，**该次无测试结论**。`bot_settings_fields` 参数改为结构体后，`cargo fmt --all -- --check` 与 workspace Clippy（`-D warnings`）通过。[新 arm64 `.app`](</Users/Henry/code/Codync/nsh-client/.nsh/out-bot-settings-20261206/Codync NSH.app>) 已重建，签名严格校验为 ad-hoc，隔离 HOME 离线启动到 20 秒上限后按预期退出，执行文件 SHA-256 `354a981d7b359649ecb0a542d4df79fded1bb978da9d0b08486d3c608667be76`；[ZIP](</Users/Henry/code/Codync/nsh-client/.nsh/out-bot-settings-20261206/Codync NSH macOS arm64.zip>)。[打包日志](/Users/Henry/code/Codync/.nsh/validation-native/package-bot-settings-20261206.log)、[签名日志](/Users/Henry/code/Codync/.nsh/validation-native/codesign-bot-settings-20261206.log)、[隔离启动日志](/Users/Henry/code/Codync/.nsh/validation-native/launch-bot-settings-20261206.log)。HostFlow Bot 原生 E2E 已累计三次失败并熔断，未重跑；`BotPersistence.test.tsx` 未执行；新包的真实 Host 保存/取消/删除及重启 UI 闭环未验收。

**2026-12-06 取消首轮失败记录：**最初尝试在 `bot_form` 的重复点击回调内移动 `Option<Runtime>`，触发 `E0525`（`FnOnce` 不满足 `Fn`）；当次试验已撤回。之后的修复与当前取消入口见本记录顶部的“Bot 取消入口收尾”；首次失败不是当前代码或当前新包状态。HostFlow 与卡住的 UI 构建仍未重跑。

**最新交付包真实 Host/模型单点验收（2026-12-05）：未通过，已停止。**直接启动本批独立 arm64 包并连接隔离 Host 2.57.2、单独 QA Bot；只发送一条普通 1:1 标记消息。包成功连到 Host 并显示该用户消息，但真实请求返回 OpenRouter HTTP 402 `Insufficient credits`（账号未购买 credits），没有模型最终回复，也没有 SSE partial。Host 记录两条历史项（用户消息 + 错误），最终回复 ID 为空；因无成功回复，未做 relaunch 持久化验收。UI 显示模型 `openrouter/MoonshotAI: Kimi K2.7 Code`，驱动 STOP 元数据则标记 `magpie/xingchi/gpt-6.1-sol`；模型身份/映射有未解释差异，本次不据此声称具体模型响应。结束报告：`oneUserMessage=true`、`realModelFinalReply=false`、`streamingPartials=0`、`historyPersisted=false`、`relaunchVerified=false`；临时 Bot 已删除，隔离 Host 已停止，源模型配置未改，未触碰生产 Host/账号，也未请求读取 Keychain。独立包 SHA-256 `3e1091f4340182a89421815c2951bdd105a772883a8f6f7a6eea649a3b055073`，未改源码、未重建/重发包。真实应用截图已在本轮观察并视觉确认 402 错误；WindowServer 按窗口号导出文件失败，未以 fixture 冒充截图。机器结果见 [隔离包聊天报告](../.nsh/validation-native/package-chat-20261205-report.json)。

**下次继续的安全选项：**(1) 由用户提供已授权且有可用额度的隔离测试模型配置，再按既有隔离方式对同一包执行一次单消息闭环；(2) 先用不含凭据的隔离配置元数据核实 UI 模型与驱动模型映射，待映射和额度条件明确后再决定是否测试。当前无需改产品代码；不得通过重发、换模型或改生产配置绕过本次 402。

2026-12-04，接续已推送的 `b2cbf471`。本批新增下述修改；上批的单层工具栏、紧凑侧栏、按需菜单、80px 空稿 Composer 和比例图片布局继续保留。本记录替换当前检查结论，历史限流记录仍可在该提交及 `.nsh/validation-visual/delivery-report.json` 查阅。本批未恢复旧任务、另开源码工作线程或修改全局模型/账户/代理配置，未修改 `official-electron/`、`nshm/`。

## 版本与原版依据

- NSH/CLI 锁定 **0.8.0**；官方只读源码 desktop **2.56.0**、commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`；实际隔离 Host **2.57.2**。未盲目升级。
- `renderer/lib/message-preview.ts`：第一非空行，去行首标题/引用/列表标记、双星号和反引号。按此移植侧栏预览，截图里不再泄露 `**640×400**` 标记。
- `renderer/views/chat/mentions.ts`、`Composer.tsx`、`ChatRows.tsx` 与官方 `docs/features/groups-and-replies.md`：补全完整成员名；原始文本/replyTo 交给 Host 路由，客户端不自行分发成员请求。
- 锁定 SDK 的 `nsh-core/src/clipboard.rs`、`element/ambient.rs`、`nsh-base/src/text_view/view.rs`、`nsh-platform-macos/src/file_requests.rs`：平台剪贴板、代码块动作与 NSOpenPanel/NSSavePanel 边界。

## 本批真实修改

1. 消息复制改为 NSH `set_clipboard`，删除直接调用 `pbcopy` 的子进程和其他平台的空实现。原来的 pbcopy 绕过测试隔离；现在原生测试的复制只写 NSH 每测试独立的 clipboard backend，不污染用户系统剪贴板。代码块复制保持独立，验证不含围栏和旁文。
2. 群聊输入 `@Be` 展示真实成员 Beta，点击插入完整 `@Beta `；候选有 Button 可访问角色。群消息根据 `data.author` 显示实际成员名，单 Bot 消息不增加常驻 Bot 标签。当前补全是点击路径，尚未覆盖官方上下键、Tab、Escape 的完整交互。
3. 新增真实 Host 群路由回归：普通消息发给 Alpha/Beta；`@Beta` 只发 Beta；引用 Beta 回复只发 Beta；`@everyone` 发两人。ACP 为确定性测试 Agent，**不是模型**；Host 自己决定路由、创建群回复线程并落库。核对实际 ACP prompt、最终 author 和历史，不只看 UI 文本。
4. 验证原生消息菜单“回复”和“表情反应”作用于正确 Beta entry。实际 Host 2.57.2 保存 `replyTo.author` 为 Beta ID、`reactions:["👍"]`；两个成员的个人主聊天最终消息数均为 0，群回复未泄漏到个人聊天。本批验证反应增加，未单独声明群反应撤销点击已测。
5. Composer 文件选择现在区分取消、错误和不合格路径：取消不修改附件；选择错误/不存在/目录/超过 100 MiB 给出反馈；同一路径去重。纯文件回归使用自建临时文件，包含稀疏超限文件；不会读取用户目录或文件内容。
6. 本批状态机回归暴露并修复一个实际竞态：较晚到达的 HTTP 发送确认可把 SSE 已更新为 sent 的旧消息重新投影为 queued，出现错误的撤回按钮。仅在客户端 UI 投影中以匹配同 Bot/entry 的 SSE trace sent 状态为准，未改 nshm/Host。新增乱序单测和“模型回复后无旧排队按钮”原生断言，修复后受控 ACP 全流程通过。

## 真实模型：本批单次有界运行通过的范围

本地工作及回归完成后，只运行一次 `tools/pi-agent-probe.py --host --ui`，输出定向到 `.nsh/validation-interactions/real-model/`，未重试或切换全局设置。本批服务未限流。

- 真正已安装 Pi + 官方 Host：前两轮 `NSH_PI_HOST_OK`、依赖前文的 `NSH_PI_HOST_OK SECOND` 分别 8.39s、5.89s。
- 原生 Composer 发出第三轮并收到 **`NSH_NATIVE_REAL_REPLY`**；Host 确认原生菜单选择的模型和 Thinking=high。
- 第四轮先实际回复 `NSH_REAL_WORKING`，忙碌期间从原生 UI 入队并撤回 `NSH_REAL_QUEUE_WITHDRAW`，再点停止；UI 恢复空闲，Host 历史有 **Stopped.**，没有被撤回的用户条目。
- 全程 **9 次 SSE partial**；原生测试 1/1。`nativeLifecycle` 为 thirdReply/stop/enqueueAndWithdraw=true。
- **真实模型审批没有触发**，历史 permission 行为 0，approvalObserved/approvalReject=false；不能把受控 ACP 的 yes/no 当本次真实模型审批。也没有真实模型多 Agent 群聊、真实模型排队自动继续的验收结论。
- 自建模型 Bot 已删除，Host 在报告写入前 wait 完成；源模型配置哈希 `sourceUnchanged:true`。配置只读、凭据仅进入隔离子进程，未读生产会话/账户或向生产 Bot 发消息。

原始脱敏证据：`real-model/pi-host-report.json`、`pi-host-events.json`、`pi-native.log`、`driver.log`。这是开发原生测试宿主的 UI + Host/模型闭环，**不是独立安装包联网端到端验收**。

## 系统 picker / 剪贴板与系统抓图：仍受阻

- 一次无 `app.onPick` stub 的原生测试尝试中，没有暴露可操作的系统文件窗口，65 秒内未获得附件；测试退出 1。证据 `picker-report.json`，原测试保存在忽略目录 `PickerInteraction-attempt.tsx`，没有把不可靠的默认失败用例加入回归集。原因未确认，不能把 fixture 路径注入视为 NSOpenPanel 已操作。
- 为验证真实面板准备了 `tools/local-interactions-qa.py --workbench`：独立临时 HOME/Host、全新 NSH dev 端口、生成的附件、240 秒上限及 finally 清理。托管启动工具的**审批卡超时，未启动工作台**；没有绕过审批或改系统权限。下一步需允许该隔离工作台启动，再实际选择/移除/上传/保存生成文件。
- 系统 general pasteboard 的实际写入/跨应用粘贴仍未验收，也未读取用户现有剪贴板。成功的复制测试仅证明 NSH 原生测试 backend 的内容正确。
- 新包离线启动时 WindowServer 确实枚举到本批进程窗口；只读系统截图工具返回 `No content produced (neither AX tree nor screenshot succeeded)`，没有取得系统抓图，未修改权限或反复尝试。
- 详见 `system-services-report.json`、`package-window-report.json`。这些阻断不能写成通过。

## 本批检查

普通检查/测试/打包/启动均经 `tools/isolated-nsh.py`，临时 HOME/CODYNC_HOME、独立 XDG 与 loopback 端口、禁用账户/Cloud bootstrap，保留真实 CARGO_HOME/RUSTUP_HOME。真实模型驱动自行隔离 HOME，未套外层以免误读临时源配置。测试创建的 Bot/Host/原生进程均按所属控制器清理；未重启用户实例。

证据根目录：`/Users/Henry/code/Codync/.nsh/validation-interactions/`。

| 检查 | 最终结果 | 证据 |
|---|---|---|
| `cargo fmt --all -- --check` | 通过；只对目标 Rust 文件定向 rustfmt | `fmt.log` |
| `cargo check --workspace` | 通过 | `check.log` |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过；中间新单测 clone lint 已修复 | `clippy.log` |
| `cargo test --workspace` | **43 passed，0 failed，3 ignored** | `test.log` |
| 隔离 `nsh check nsh-client` | 通过 | `nsh-check.log` |
| `App.test.tsx` | headless **6/6**、macOS **6/6** | `app-headless.log`、`app-native.log` |
| `UiVisual.test.tsx --target macos` | **1/1**，11 路由 | `visual-routes.log` |
| `LocalInteractions.test.tsx --target macos` + 实际 Host/wire 校验 | **1/1**，四组路由/引用/反应/个人 lane 隔离 | `local-report.json`、`local-acp-wire.jsonl`、`local-native.log` |
| `HostFlow.test.tsx` | headless **1/1**、native **1/1** | `host-flow-final.log` |
| `CoreChat.test.tsx` 受控 ACP | **1/1**，流式/草稿/队列撤回与自动继续/停止/审批 yes/no；非模型 | `controlled-driver.log`、`../validation-core/controlled-chat-report.json` 与 wire |
| `NormalScene.test.tsx` 正常视觉 fixture | **1/1**，图片比例、输入增长等保留；非模型 | `normal-scene.log`、`../validation-visual/report.json` |
| 真 Pi 原生第三轮、停止、入队/撤回 | **1/1**；真实审批未触发 | `real-model/` |
| 真系统 picker / general clipboard | **未通过/未验收**，见上节；不计回归通过 | `picker-report.json`、`system-services-report.json` |
| 新包 package / 严格 codesign / 隔离启动 | 通过，ad hoc；两次 20 秒离线存活后结束 | `package.log`、`codesign*.log`、`package-report.json` |

3 个既有 ignored（全接口绑定、Direct 配对加密 E2E、私有 Relay E2E）未运行。NSH 原生测试仍提示 Tokens 平台不支持、WindowServer 图为空；导出聊天图是**进程内原生渲染**。SDK package runner 摘要有 1 条未展开 warning；与项目 clippy 零警告结果分开记录。

## 新包、截图与后续门槛

新包：`/Users/Henry/code/Codync/.nsh/out-local-interactions/Codync NSH.app`。

arm64 可执行文件 SHA-256：`eed9f120d9da594e3d77a8e31e5f7e5c9d81b66d3c9200d1a1f87fab5b3a2536`。源码哈希与最终检查、包报告一致。没有 Developer ID、公证或安装升级验收。

本批已打开人工查看的图，均在 `/Users/Henry/code/Codync/.nsh/visual/`，均为进程内原生渲染：

- `normal-scene-image.png`：正常多轮中英/代码/图片 **fixture，非模型**；侧栏 640×400 的双星号已净化。
- `interactions-group-fixture.png`：**确定 ACP，非模型**；真实 Host 的 Alpha/Beta author、@、引用和反应。
- `interactions-real-lifecycle.png`：**本批真实 Pi**，三轮历史、第四轮实际回复与 Stopped；撤回条目不在历史。
- `interactions-clipboard-fixture.png`、`interactions-mention-fixture.png`：复制与 @ 候选，**确定 ACP，非模型**；复制内容只在独立测试 backend 验证。
- `interactions-real-third.png`：本批真实原生第三轮成功。官方 Scout demo 仍为上批不同对话的只读参考，未取得同状态配对，不报告百分比。

仍需：系统 picker/系统粘贴板实操、@ 补全键盘操作、完整 Bot 编辑字段/模板库、真实模型多 Agent/审批、活跃群未读处理及更多 Entry/大历史压力。Workflows/SSH 本批未扩展。

账号/设备下一步的具体前置条件：允许隔离原生工作台；可用的 Clerk 测试登录与允许 `dev.codync.desktop.nsh://callback` 的回调配置；用户在系统浏览器自行完成认证；只操作测试会话的 Keychain 登记/撤销；一台可运行客户端并确认扫码/六位码的真实 iPhone；用户明确允许隔离测试 Host 的 LAN 或测试 Cloud/Relay 路径。不得改生产 Host 绑定、读取生产 Keychain/会话、虚构设备或把内存协议测试当手机互通。**这些真实 Clerk/Keychain/iPhone/Cloud/Relay/手机消息验收仍未完成。**

## 远程文件、审批和运行设置增量（基线 2f6b2a1）

新增真实加密上传/下载与内联预览、服务端选项驱动的审批允许/拒绝、Agent 能力菜单及模型/Thinking 高级配置。断线、回执丢失、重连、撤销与禁止重放由同一 native surface + 真隔离 Host + 确定 ACP 验证；真实模型、正常 Clerk 登录后的 RemoteRuntime UI 全链路与 iPhone 仍未验收。账户页增加登录/登记明确确认、callback 去重和按用户隔离的本次登记状态。新增 15 条边界单测，workspace 64 passed / 3 ignored；本批必要回归结果、fixture 边界、截图与未完成项见 [新专项记录](nsh-remote-features-validation.md)。前文 Pi、群聊、配对及私有 Relay 等为历史证据，不重复计作本批成果。系统 picker/general clipboard 保持未验收，没有重试启动审批或换通道。

## 加密远程对话与配对轮询增量（2f6b2a1 历史批次）

本批补齐真正的远程 Bot/历史初始回放、按认证电脑与连接世代隔离的加密文字/历史/停止、显式重连与不重放策略，以及配对请求自动刷新。新增 macOS native 配对发现/确认 + 真实隔离 Host/加密协议 peer/客户端镜像整合；另跑隔离私有 Relay。完整步骤、证据分层及仍缺的 Clerk/Keychain/真实手机/生产 Cloud 验收见 [专项记录](nsh-remote-access-validation.md)。native 测试截图为 SDK 进程内 render，不能当 WindowServer 实拍或官方同状态对照；没有相似度分数。系统 picker/general clipboard 启动审批仍未验收，未换通道或重试卡片。

# NSH TSX 全项目统一开发计划

日期：2026-12-08
官方行为基线：`official-electron/`，desktop `2.56.0`，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。
客户端框架基线：仓库锁定的 NSH `0.8.0`。
续作核对起点（2026-12-09）：`codync/nsh-tsx`，当时 HEAD 与 `origin/codync/nsh-tsx` 均为 `40ca293bfa1ec3dfeb59f77acd698e6ec06166bd`（`feat(usage): add native drag ordering`）；之后实际推进提交见执行记录。工作树只保留未跟踪的 `docs/nsh-tsx-remote/` 交付审计材料，不读取或改动该目录。
当前续作核对点（2026-12-09）：本阶段起始 HEAD 与 upstream 为 `142141624617b11927f9d0085e94b5f532da1d12`；计划登记提交为 `ed1295c3fd879da345d3b3f9c2304a43ae64daaf`，之后精确审入提交 `7ad3d075cf574050406393c1913dde4e5491b490`，推送后分支与 upstream 一致。工作树仅有未跟踪 `docs/nsh-tsx-remote/`，保持不读取、不暂存、不修改。前述 `40ca293` 保留为历史起点，不再代表当前基线。
本续作阶段起始 `codync/nsh-tsx` HEAD/upstream 为 `d2b28ef64e110a2694f6855ce410c106d3d1d9d5`；唯一既存未跟踪目录仍为 `docs/nsh-tsx-remote/`，不得读取、暂存或修改。U7 Artifact 保存和 U6 Extensions 已安装汇总已推送；本续作后续推进记录在文末，包括 TSX 类型/夹具修复、精确审入 native Bot-file read、当前分支验证与 macOS 构建/打包。

本文件是当前实施的统一调度与状态索引，不替代官方逐文件索引、功能 ID 矩阵、阶段证据和 frozen native contract。旧文档如有进度冲突，先以当前集成分支源码/提交、对应冻结交付物及原始验证日志核实，再更新状态；不得从 checkbox、页面存在或静态 patch 推导完成率。本计划不估算百分比或工期。

2026-12-10 当前续作：从 `6038b5421ace099c1dd086a25df0a9e35a051e8b` 建干净集成分支 `codync/nsh-library-io-integration-20261210`，隔离树为 c39 同级 `library-integrate-20261210`。用户后续明确授权“继续执行，给你全部权限”，主会话确认可运行必要测试/check/build/package；下文历史熔断记录保留作历史，不覆盖此次新授权。生产 Host/凭据/Keychain、真实 Remote、旧 native owner 树、18 个保留路径与未跟踪 `docs/nsh-tsx-remote/` 仍不触碰。此次 U7.3 状态及实际验证以文末为准。

2026-12-10 当前整合核验：主集成 `codync/nsh-tsx` 从 `3308512537996006916c0c05d16b0639da533796` 快进到产品代码提交 `fe2ca8a720daab458735ca27c7b0017c798de7bb`，逐提交接入 computer-name / nearLimit native seams 与 TSX；再精确挑选 fixture 单提交 `4ada27e97ee6d44c3e69a2a15b7f9b247b34e11f`（原父 `d122f5e5edfbe04b2ee6d8390a98f84365e758b6`，仅 11 个 fixture 路径，不合并 owner 分支），以 `7fb5ce3fd9a1706dc1ccc29ce8d3370e72536ce8` 修复并验证，随后更新安全 test harness 与验收记录。状态快照时 HEAD/upstream 为 `c1ab20cd7efdde347f99f28eeada0146211ba522`（本条仅更新计划文档）；未跟踪 `docs/nsh-tsx-remote/` 保持原样。当前准确测试、包与 OS 限制见文末“当前整合验收”。

## 状态规则

- **未开始**：尚无可确认的实现阶段。
- **进行中**：有源代码实现，但尚缺定义中的关键工作或证据。
- **已接线待验收**：源码和冻结依赖已接入；构建/运行/真实目标仍未证实。
- **依赖阻断**：缺准确 native seam、平台能力、服务/设备或新的合法验证条件；只推进不依赖部分。
- **验证熔断**：对应测试/构建/UI/Host 方向的预算已耗尽或被明确停止；不得换名字、filter、fixture、入口重跑。
- **完成**：该阶段范围内的官方行为、精确契约、运行证据和风险清单均闭合；不代表整个迁移完成。

每个阶段实际执行时，先复核分支/工作树和输入清单，再只修改所属文件；native 与 TSX 分开审查、分开提交。阶段代码通过静态边界检查后，按已授权的阶段 commit/push 规则推进；熔断方向不运行。验证只有在目标本身、fixture/依赖路径或授权条件发生有证据的实质变化且负责人确认不等价重跑时才重新评估，不自动重置计数。

## 统一阶段

### U0 — 基线、矩阵与状态一致性

- **状态**：进行中；追踪基线 `aa07388` 已提交/推送。U0a 已校正当前 native/TSX 集成摘要和旧文档入口；本轮新增 [`U0 可审计 inventory`](nsh-tsx-u0-inventory-20261210.md)，列出 768 个官方文件来源分母、27 个功能 ID 等权完成率口径及当前组件/TSX/native/验证/owner crosswalk；逐文件行为审计仍需按功能节点逐步补充，不能将矩阵本身计作功能完成。
- **范围**：锁定官方 Electron/NSH 版本、当前分支与 native 集成提交；逐项交叉核验 `nsh-migration-inventory.md`、`nsh-migration-plan.md`、`nsh-ui-parity.md`、`nsh-tsx-status.md` 和阶段 HANDOFF/日志。纠正“未接入/待 native”与已提交代码不符的陈述，不删除历史证据。权重使用官方功能 ID 等权，不按 LOC/主观复杂度估算。
- **前置**：无。每次续作确认 branch/HEAD/upstream 与 untracked 用户交付物。
- **完成定义**：功能 ID、UI 路由和阶段日志均指向同一状态；所有新增 native commit 有 parent、manifest、路径及内容 hash 的独立审查记录；未执行、失败、部分通过、视觉/Host 未验收分别列明。
- **验证/风险**：只做只读 Git/文件审计与静态文档核对；不借此重跑任何冻结测试或修订旧日志结论。现有 inventory 的全量 checkbox 是原始索引，不单独代表当前状态。

### U1 — NSH 运行基座、启动、导航与本机 Host

- **状态**：进行中；连接进度/轮询故障恢复、串行 Bot 选择和主要导航已有分阶段提交；完整类型、最终构建和安装包仍未验收。
- **范围**：`WIN-01/02`, `NAV-01` 及桌面启动、Host 连接/健康/错误/加载/恢复状态、路由、主窗口基本生命周期、空/离线态。
- **前置**：U0 核对；NSH `0.8.0` 生成声明与匹配文档；Host/runtime capability 以实际合同为准。
- **完成定义**：从已安装开发/发布构建可启动，用户可进入每个已实现页面；Host 未安装、未连接、加载中、轮询错误、恢复失败和关闭均有真实准确状态；能力不支持时明确禁用，不伪装在线。
- **验证/风险**：统一 check 已三次且退出非零，禁止第四次及等价重跑；此前检查后的静态 TSX 修复尚未获得新类型证据。启动/视觉 runner 曾拒绝截图，不能以 headless 结构断言替代真实平台截图或正常安装验证。

### U2 — Bot roster、选择、配置与 memory

- **状态**：进行中；基础 roster/搜索/折叠、隐藏/恢复保护、模板预填和若干配置能力已接入；nearLimit 已按 Host symbolic contract 接通 BotEditor 写回，严格沿 `updateBot` canonical receipt，且不生成 token 阈值。完整 editor/import、lead 契约后的行为验收及 memory 写入范围不完整。
- **范围**：`BOT-01/02/03`，Bot/群聊创建与删除、身份稳定选择、分组/排序/隐藏、模板/导入冲突、folder/worktree/model/options/permission/connectors/skills、自定义图标、memory 文件和状态。
- **前置**：U0；隐藏需投影中可信 `bots[].lead`（只能显式 `false` 才允许隐藏）；写操作必须沿冻结 `FeatureClient` contract。
- **完成定义**：逐项按官方菜单/字段/schema 完成，可编辑字段读回准确；unknown、截断、offline、权限拒绝不伪成功或覆盖已有值；memory 的 read/write 能力、来源与版本边界明确。
- **验证/风险**：真实 Host 与生成 bindings 仍未整体验收；文件夹 picker、导入/导出、完整高级表单及真实 memory 生命周期单独记录。不得猜 `ownFolder` 等缺失投影。

### U3 — 主聊天、消息、历史、发送与附件

- **状态**：已接线待验收；TSX 主聊天分页状态层与 final `mainHistory` bridge 接入，支持可信窗口/journal 的静态状态逻辑；聊天发送、草稿、停止回执、附件暂存、引用按需旧页跳转与发送后回到最新等路径有源码和局部隔离证据。最终 native 绑定、统一类型及真实 Host E2E 未验收。
- **范围**：`CHAT-01/02/03` 的基础路径：主聊天首载/refetch/分页/SSE/撤回、正文/队列发送与失败恢复、停止原请求审阅、草稿/引用、文件选择/切片上传/发送/移除、状态卡和基础 markdown/trace/permission/decision。
- **前置**：U0；精确 `mainHistory` typed read + window/journal contract；NSH `File`/`Uint8Array` 与 Session upload declarations；保留 Session/Bot/selection/history generation 身份。
- **完成定义**：成功 refetch 仅在新窗口成功后替换旧缓存；失败保留旧页；每个 Bot 连续消费有界 journal；缺口/overflow 取消迟到页并安全重基；发送/停止结果按 terminal receipt 显示；附件只消费一次，Unknown 不重发，失败草稿可显式恢复/放弃。
- **验证/风险**：main-history 的 15 项 TSX 与 7 项 native 新增测试均未运行；历史、统一 check、Host/截图等熔断保持。草稿、发送、附件的局部 QuickJS 证据不等于当前生成 bindings、磁盘持久性、Picker、Host 流式或真实发送可用。附件 picker/系统保存/剪贴板不得用路径输入替代 OS 行为。

### U4 — Threads 列表、线程 transcript 与 task queue

- **状态**：已接线待验收。`threadHistory` 与 work-queue frozen native commits 已在集成历史；队列五动作的 TSX explicit-owner bug 已修复并推送；列表过滤/分组/折叠/排序已实现。线程分页末轮有失败且修正后未复跑；队列 12 项 TSX 与 11 项 native 测试未执行。
- **范围**：`CHAT-04`, `THREAD-01`：跨 Bot 行身份、列表筛选/分组/排序、打开线程、transcript 旧页/合并/失败保留，First/Start anyway/Cut in/Stop/Retry 与确认/receipt/Unknown。
- **前置**：U0；冻结 `threadHistory`/work-queue contracts；显式 owner/task 唯一性；session/generation/context fencing；不同 Bot 的独立锁。
- **完成定义**：每个 row action 按官方资格复核最新 owner/work；五个 queue method 必须保留明确 `botId/taskId`，允许目标 Bot 与 selected chat 不同或当前无选中聊天；提交后的回执仍属于原 request/scope，Unknown 不 ACK、不重放。
- **验证/风险**：native work-queue 源码已冻结集成，不能以此声称当前二进制/Host 可用。线程列表同状态/同时间排序保留 Host source order，回归用例未运行。U4a 文件夹分组、最近读取的电脑名分组和 active 组合排序已静态接线；电脑名实时元数据仍缺，不合成字段或扩大产品语义。

#### U4a — 线程列表分组/排序兼容与投影

- **状态**：U4a.1 静态兼容审查完成；U4a.2 已冻结，U4a.3 已独立审入并推送 `f488f167a5bdacbba05df39e2b8409e8385907cc`；U4a.4 分组/组合排序已静态接线待验收。Native Session computer identity/name contract 已精确接入 `dba354f`，TSX 现在直接消费同一 `poll().snapshot.computer`，包括 fallback 与实时 name event；busy/closed 或无有效 ID 时清除旧电脑身份，不从 Bot/路径推断。真实 Host/UI 仍待验收。详见 `nsh-tsx-work-projection-integration-20261208.md`。
- **基线/owner 门禁**：已批准 parent 固定为 `3fb761ae9193e84c7655ababad3c3cfed531a4d0`，approval `07468e7c-5825-42e0-a450-2d7f20c6671b`。`bbac8b4af3fcf81ca12f6964cef4184640d8b4e2` 不作为父基线。native `codync/nsh` owner 树的 18 个既存未提交路径不触碰、不重置、不复制；实现只能在获批的新隔离树进行。`17090ea` 及后续集成提交不改变固定 parent；后续审入仍须核对实际 HEAD 与三文件差异。
- **字段兼容矩阵（U4a.2 冻结实现与 TSX 消费）**：
  - `Bot.config.cwd`：已存在的公开 config 字段；官方展示值遇 `managedWorkspace` 为空。不可用它填充 `work.folder`，不得把托管路径泄漏为 Bot 的展示工作目录。
  - `work.ownFolder`：冻结投影严格复制 boolean；Host 通常仅真值发 `true`。缺失按官方 normalize 为 `false`，只能据显式标记分类，不能按路径/ cwd 推断。
  - `work.folder`：冻结投影复制 string/null、保留缺省；TSX 缺/空归一为 `null`，gone/removed worktree 的旧目录由 Host 省略，不从 Bot.cwd、旧缓存或 task 文本补值。
  - `work.worktree`：冻结投影保留 null 或成对 string `{branch,path}`；缺任一字段、worktree 已移除或 path 单独出现均不得推断 worktree；不输出内部 cwd/base。
  - `work.source`：现有 `source.kind/id` 可包含 `routine`/`request`。Routine 分组键只用 `source.id`，id 缺失时回退 `task.title`；Request 不使用其 id 做 routine 分组；own/user source 可缺省。
  - `work.createdAt/source.id/startedAt`：已核当前 projection 原有字段，U4a.2 未改其语义。
  - `work.endedAt`：冻结新增，严格 integer/null 并保留缺省；TSX 活动时间键为 `endedAt ?? startedAt ?? createdAt`，0 不作为缺失。不用 `updatedAt` 替代。
  - `computerOf`：不属于 Bot/work；官方取所属 store `hello.name ?? computer.name` 并由 name event 更新。TSX 需从 Session/computer 元数据提供；native `hello.name` 可读不等于 name-event 实时更新已接线。缺失时不得以 Bot 名或默认字符串冒充电脑身份。
  - **完整性/截断**：保留 poll `truncated`、Bot `truncated`、`workTruncated` 及预算标记。partial roster/work 不能宣称完整分组；截断路径不可作精确分组身份，不可隐藏、吞并或清除原截断状态。当前 `ThreadRow` 动态 `JsonObject` 与 `collectThreads` 不形成专用字段验证/完整性矩阵；队列动作的截断防护不等于列表分组完整性。
- **官方分组与排序语义**：分组选择须扩展为官方 `folder | bot | computer | none`；排序应允许 `status` 与 `active` 同时开启，而非互斥 `status | created`。needsYou 仍单列置顶；组内 status 顺序 working、waiting、ended，再按 active key（endedAt/startedAt/createdAt）或仅 createdAt 排序。Folder 模式优先级为 routine → ownFolder → 普通 folder；普通 folder 仅当有有效 folder、无 live worktree 且 `folder !== owner 展示 cwd`。Routine 缺 id 用 title 回退，request source 不变成 routine。Worktree 线程不因 worktree path 另造 folder 组。Folder/routine/no-group 的组顺序跟随已排序 rows 中各组首次出现；bot 组按 roster 首次出现顺序，computer 组按 roster 中 computer 首次出现顺序，去重但不按名称/路径排序。已有 needsYou/状态过滤与 query 在分组前应用的客户端行为应保留，并确认不会让 partial roster 的组看起来完整；不凭空引入原版没有的过滤规则。
- **U4a.1 审查时 TSX 兼容面（HEAD `e16314296b0963203a33c55162493a4f0cae0a82`，保留历史依据）**：当时 `ThreadGrouping = bot | none`、`ThreadOrder = status | created`；filter/query 后按 status + createdAt + sourceOrder 排序，needsYou 单列，bot groups 沿 roster。`ThreadRow.task/owner` 为 `JsonObject`，当前/归档行按 owner/task 去重；旧 enum 非法值使偏好恢复报错。U4a.4 据此保留旧 enum 语义，新增 typed metadata、分组项和独立活动排序，不使旧保存值失效；原始 task/owner 仍供既有动作使用。
- **依赖节点与顺序**：
  1. **U4a.1（完成）**：只读核对官方排序/分组与当前 TSX 类型/偏好；产出本节矩阵，不改 TSX/native 代码。
  2. **U4a.2（已冻结，运行未验收）**：批准 parent 上的 `61c54266288e627c21ce5dddf406864b3cf25773` 仅三个约定文件；无 schema/命令/Runtime/Snapshot/native 导出/TSX 改动。每 Bot 16 KiB、work 最多 200、poll 2 MiB 与截断逻辑未改。3 项纯投影测试源码执行 0。
  3. **U4a.3（静态审入完成并推送）**：实核 parent、三路径 SHA256、基线至集成 `214cfd46559779ad0f8ac551ef65bd443ef391b6` 的 native 路径无差异；精确 cherry-pick 为 `f488f167a5bdacbba05df39e2b8409e8385907cc`，无整分支 merge。主会话已澄清本阶段没有独立 HANDOFF/manifest/patch 文件，三项 blob SHA 即 manifest；无格式信息的 patch SHA 不列作可复现证据。
  4. **U4a.4（静态接线待验收）**：TSX 阶段 `8ac4ab4ad7d0adbd9ac25f6f285f42fdce24a114` 已推送，typed metadata、folder/bot/computer/none 分组、独立活动排序开关、旧偏好兼容、Session/generation 绑定的 hello.name 读取与显式刷新、partial 提示已接线。旧 `threadOrder=status/created` 保留为状态排序开关，新 `threadActive=false` 默认保留旧时间序；两者可组合。新增5项模型及2项偏好用例源码未运行；既有 UI 菜单选择器随文案修订但未运行。
  5. **U4a.5（已接线待验收）**：Native `session-computer-name-contract.md` 冻结 Session-scoped `snapshot.computer` 的 ID/name/fallback、SSE name event、session/generation fence 与 busy/closed 语义；TSX 移除独立 `hello` 读取，电脑分组只消费当前 store 的可信 poll projection。真实 Host name event、重连、可见 UI 仍未验收。
- **完成门槛**：contract 精确冻结字段来源、缺省/null/removed、worktree pairing、Session name 更新、partial/截断预算和稳定组序；native patch 经获批基线与逐文件哈希审计；TSX mapping 与官方语义逐项对应；验证目标、依赖闭包和副作用须符合用户授权与隔离要求。早期“build/check/test/fmt/Host/Remote/UI 均禁止”为当时历史门禁；用户后续已授权必要测试/check/build/package，但真实 Host/Remote 与 OS/UI 验收仍须在具备明确隔离/目标时分别进行。阶段如无法合法验证须标“静态接线待验收”，不可宣称列表完整或 parity 完成。

##### U4a.2 已批准的唯一 owner 方案

- **建议 parent**：`3fb761ae9193e84c7655ababad3c3cfed531a4d0`。本集成任务只读核对了本地精确父链 `0da30679038a9457f1abebc72fbe99f00c8cf3ff` → `7aaa034ab63b82bdf366e5e0e0c9a51e58f73e07` → `3fb761ae9193e84c7655ababad3c3cfed531a4d0`；核对时 HEAD 与本地 origin tracking ref 一致，本轮未查询远端。
- **隔离位置（已批准）**：branch `codync/native-work-projection-u4a2-20261208`；worktree `/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/worktrees/native-work-projection-u4a2-20261208`。owner 报告已冻结且 clean；本阶段仅以 Git commit/blob 审入，没有改写或复制 owner 工作树。交付目录曾只读定位，主会话澄清不存在独立目录后停止查找。
- **建议仅三文件**：`nshm/src/bridge/projection.rs` 增加 `ownFolder/folder/worktree.branch+path/endedAt` 只读白名单与文件内纯投影 `cfg(test)` 源码；新增 native ext 的 `work-projection-contract.md`；`nsh-client/ext/codync-native/feature-contract.md` 仅最小链接说明。权限不含其它代码、TSX 或既有协议改写。
- **已有依赖（owner 审计报告，非本轮重审）**：queue `366a220851f2cc6c317ef931f9226b596f569709` 本身非集成祖先，等效 `a99c237` 已在祖先链，owner 报告二者 patch-id 相同；`nshm/**` 与 native ext 共 72 路径树完全一致。queue/Session/history/lead 不重放。本次转交的 patch-id 只有缩写 `602b…`，不补造完整值；未来冻结 manifest 必须携完整哈希供独立审入。
- **旧树保护（owner 审计报告）**：旧 `codync/nsh` HEAD `e8d854a…`，12 modified + 6 untracked，无 staged；17/18 blob 与其保留基线一致，`lib.rs` 保留之后两个历史修复。转交的 baseline patch SHA 仅 `887…`，完整 blob/SHA 以 owner 原报告为准；本集成任务没有访问或修改该旧树，不把旧树作为实现输入拷贝。
- **批准与验证**：主线程已通过 `07468e7c-5825-42e0-a450-2d7f20c6671b` 批准上述 parent、worktree/branch 和三文件权限；e5 owner 负责隔离树实施，集成者不改其工作树，也不查询/轮询进度。owner 只读审计不构成编译、测试、格式或 Host 验收。name-event 实时更新不在三文件权限内，computer context 的剩余依赖不可借本阶段宣称解决。所有冻结验证继续禁止。

### U5 — Workflows 列表、编辑、画布与运行记录

- **状态**：进行中；工作流基础 CRUD、字段/图编辑、revision/undo、runs、镜头、笔迹、多选/注释、拖线/小地图/pin 有不同程度代码和测试记录，但当前整体验收未通过，多个目标已熔断。
- **范围**：`WORK-01` 全部官方能力：列表、图/节点/边、schema 校验、属性表单、历史与撤销、画布平移缩放/适配、笔/标注、集合编辑、直接拖线、小地图/pin、run/step/activity、在线/错误状态。
- **前置**：U0；官方 `workflow` schema 与 NSH Canvas/Pointer API；真实 workflow ID/baseRevision；不得触碰 native owner 路径。
- **完成定义**：原始字段和身份保真、保存冲突/Unknown 安全、撤销重做边界正确；实际 NSH 可访问各操作；运行数据按官方事件呈现；逐目标清单记录未实现和未验收项。
- **验证/风险**：统一 check、workflow width/camera/drawing/collection/links 既有计数与失败保留；不因统一计划或新组合目标重跑。真实尺寸/定位与截图需按已记录的 runner 约束处理，UI 验收要求结构化断言及合法真实渲染图模型审查；既有 screenshot runner 被拒绝，不重试或以 in-process 图冒充系统截图。

### U6 — Routines、Extensions、Connector/OAuth 与自动化

- **状态**：进行中；routine 基础 CRUD 与 webhook 页面、Connector 编辑/OAuth 基础 UI 已接线；冻结 native增量已集成；复杂来源编辑、运行与认证/Unknown 状态仅部分有隔离证据。
- **范围**：`ROUT-01`, `EXT-01`：Routine trigger/timezone/folder/cron/webhook/history/failure/retry；Agents/catalog/logins/connectors/skills install/edit/remove、credential safety、OAuth one-shot。
- **前置**：U0；最新已集成 feature contract；保存/读取的 owner/generation identity；Secret 不进入 poll/log/持久化 UI state，显式 Webhook/OAuth 一次性消费仅按冻结契约短暂展示。
- **完成定义**：表单与官方字段一致；提交等待 terminal evidence；保存后验证失败和回执丢失按 Unknown；OAuth 表示仅启动或实际认证，Webhook 只针对实际保存且合格的 Routine；没有 raw endpoint 或伪成功。
- **验证/风险**：Connector/Webhook 方向三次限制仍在，失败用例修正未复跑；统一 check 熔断。不得换名/fixture/入口重跑同方向，不做生产 OAuth、Host 凭据或外部服务调用。

### U7 — Library、Artifacts 与本地内容

- **状态**：进行中；Library 主 UI/Artifact 读取、分块校验、rename/reply、Artifact「Save as HTML」、Bot FileRow 系统保存与 Artifact 系统打开均已有 native/TSX 接线（U7.1–U7.3）。Bot FileRow 按 exact loaded-entry/file 资格、20 MiB 限制和整文件 SHA 校验；Artifact 保存按 native receipt 身份校验；openArtifact 仅报告系统接受，不声称浏览器启动。真实 Host、OS picker/default-app、外联隔离 VM 与视觉验收仍未完成；Artifact Viewer 内部外链的 recent-user-gesture fence 仍属独立缺口。
- **范围**：`LIB-01`：列表/分组/预览/编辑标题/版本/hash/下载导出/Artifact metadata 与历史；HTML/链接/iframe 隔离和风险提示。
- **前置**：U0；精确 `readArtifact`/`renameArtifact`/reply contract；文件输出必须有真实系统保存 seam 才能说已保存。
- **完成定义**：正文与 metadata 一致、hash 验证；跨 Bot/entry revision 的读取和编辑保护；下载/保存只在真实 adapter 成功时报告成功；不执行或主动加载不可信 HTML/资源。
- **验证/风险**：无 FileDialog 声明时不能猜 API；当前二进制绑定和真实 Host未验收；CDN/外部资源须按安全允许列表逐项明确支持/禁用。

### U8 — Settings、Usage、Network、Computers、账户与 Remote

- **状态**：部分进行中；本地偏好/存储恢复、Usage/Network/Computers 与账户/配对基础 UI 有实现；真实账户、SSH、云与端到端设备行为未验收。Remote 产品入口保持禁用。
- **范围**：`SETTINGS-01/02/04`、`SYS-01` 账户/权限/设备相关：基本偏好、服务用量、网络、This Mac、SSH、Cloud、pairing/authorized device、account login/logout/delete 与安全状态。
- **前置**：U0；Remote native durable scope/revision/client 初始化副作用合同；SSH/FileDialog 等只接受真实冻结 native seam；真实认证/账户测试必须专门授权和隔离。
- **完成定义**：本地设置恢复成功前不写；读失败保留旧值暂停写；更新合并；account scope 切换立即 fence 旧操作；跨 scope 晚到回执只记原操作；Remote 仅在真实 API/绑定/状态全部实现和验收后解禁。
- **验证/风险**：Remote 编译/测试方向三次熔断，入口禁用，不实例化或自动 startRemote；SSH native 及部分 capability 尚不支持；无生产账户/Host、OAuth、Keychain 或真实 SSH 操作。

### U9 — OS 集成、Voice/Call、Screen、Tray、Island 与 Updates

- **状态**：部分进行中；系统听写/朗读、Tray、通知与手动 updater 已有 TSX/NSH 接线；本轮补齐 Tray 活跃队列任务停止入口。实时 Call/音频设备、Screen/Computer Use、Notch Island、自动 updater feed 与真实 OS 授权/验收仍缺契约或隔离条件，不能由现有能力外推。
- **NSH 0.8.0 / Electron 原行为逐项审计（2026-12-10）**：
  - **Voice/Call**：NSH `nsh-extra` 提供 `Speech.available/start`、BCP-47 `lang`、开始/中间/最终结果、stop/abort 与系统首次权限请求；`codync-system` 提供单实例、有界 16 KiB、75–400 wpm 的 `SpeechOutput`。当前 TSX `ComposerDictation` 和 `ReadAloudButton` 已用这些直接能力做草稿隔离听写与本机朗读。官方 `VoiceChatSettingsView`/`CallView` 还支持多 Provider、实时双向音频、音频设备、会话质量/重连、声学模式及云端凭据；NSH 声音识别/朗读 API 不等于这些能力。NSH 声明没有屏幕/麦克风流设备选择或 realtime call session API；保持实时通话与设备 UI 不可用，不发起 provider 请求或权限探测。
  - **Screen/Computer Use**：NSH 公开 `nsh/desktop` 有通用 Window/Display/权限等应用 API，但当前 0.8.0 生成声明无 screen capture、WebRTC 屏幕流、computer input 控制 API；Native Host 也没有这条可信 session contract。通用 `Window` 不可替代截屏/输入授权；继续明确未接入，不造静态假画面或模拟控制。
  - **Tray**：NSH `nsh/desktop` `Tray.set` 原生支持 macOS menu bar、Windows notification area 与 Linux StatusNotifierItem（GNOME 需 AppIndicator extension），并支持平台菜单。当前 `installDesktop` 已接 tray、主菜单、Bot 跳转与 quit；官方 `main/tray.ts` 还向 Bot 子菜单暴露活跃 Bot 的 Stop。新增托盘队列任务项仅枚举完整、唯一且未截断的精确 `{botId,taskId}`，点击重新用现有 `workQueue` capture/eligibility/generation fence 后调用 `stopWork`；不伪称一次停止 Bot 全部聊天/工作，也不启用 unsupported 平台能力。
  - **Island/Notch**：NSH `Window` 有 panel/floating/level 等普通多窗口能力，但生成 API 不提供 macOS notch/safe-area 锚点、系统 Island 生命周期/专属面板层或官方 summary channel。官方 Island 依赖 renderer summary、动态屏幕几何和单独 panel/动画；普通浮窗不可等价实现。保持缺失，不展示冒充 Island 的通用面板。
  - **Updates**：NSH `nsh/updater` 可安全校验签名、manifest、包大小/hash，并有手动 check/download/install 及内置 `promptForUpdate`（带系统偏好/quiet 检查）。当前 TSX 已有手动流程；当前 `nsh.json` 没有 `updater` source/GitHub feed/信任 roots，故更新检查按 NSH contract 会返回无来源，不可增加自动网络检查。官方 Electron 自动检查/下载偏好是另一套 `window.codync.updates` service；无等价偏好读写合同，不映射成普通 TSX 本地偏好。待 release owner 提供签名根、源及发布流程后可接 NSH updater；本轮不猜来源或外联。
  - **Notifications/Clipboard**：NSH `Notifications.permission/requestPermission/show/close/closeAll/on/setBadge` 与 `Clipboard` 是公开 API；当前回复通知和 press 路由、剪贴板权限在具备 UI/动作处已部分接线。通知授权、OS 投递及剪贴板真实读写需对应系统授权与隔离验证，不能用 mock 等同 OS。
- **范围**：`SETTINGS-03/05`, `SCREEN-01`, `ISLAND-01`, `TRAY-01`, `SYS-01/02`：麦克风/实时语音/系统语音、screen viewer/computer use、tray/notification、macOS Island、多窗口/deep link、updates、文件 picker/save/drag/drop/clipboard、访问性/国际化。
- **前置**：U0；每项 NSH 0.8.0 生成声明和对应平台 native API；涉及权限时有隔离测试环境和明确用户授权。
- **完成定义**：入口、权限、生命周期/断线/错误/撤销与平台差异完整；无 OS API 时提供明确不可用态；平台范围按实际 macOS/Linux/Windows 证据分别标记。
- **验证/风险**：截屏/UI runner、系统 picker/clipboard 与 screen 方向部分停止；不尝试旧熔断路径、不访问用户隐私/真实设备。此阶段须按官方原行为与实现价值排序，不以填矩阵为由同时启动多个高风险 native 子项目。

### U10 — UI parity、可访问性与完整表面审核

- **状态**：进行中；有全路由/状态材料及历史 screenshot/model review，但逐页同状态官方对照并未完成，且截图 runner 存在限制。
- **范围**：`nsh-ui-parity.md` UI-01…UI-24、官方 `renderer/` 逐文件索引中与产品可见/可访问行为相关条目、键盘/focus/读屏/字号/暗色/窄屏/加载错误空态。
- **前置**：U1…U9 对应功能有可检查 UI；官方同状态截图/可合法运行的 NSH platform target；官方截图来源可解释。
- **完成定义**：每路由有入口与状态矩阵；对照源/版本、测试尺寸、Window state、PNG 实际尺寸、绘制来源、model review 与缺失项可追溯；分数仅限同状态成对比较，不给无证据项目评分。
- **验证/风险**：headless assertions 不等于视觉；进程内渲染不等于 WindowServer 实拍；两次拒绝后不重试 screenshot runner，不改变参数绕预算。

### U11 — Packaging、跨平台、升级与最终验收

- **状态**：未完成；开发阶段 TSX/native 组合、类型、发行构建、平台安装升级和正式签名/公证仍未全验收。
- **范围**：`WIN-01`, `SETTINGS-05`, `DATA-01`, `DIST-01` 及全项目 release：应用/Host packaging、数据迁移/备份/清除、签名、公证、安装/升级/回滚/卸载、多平台构建。
- **前置**：U0…U10 对应的阻断关闭；合法解除 build/test 熔断的明确条件；版本化安装环境、测试 Host 与平台资源。
- **完成定义**：clean build 的 TSX/native type 与 bindings 一致；必要的格式/lint/测试、隔离 Host/E2E、真实打包/启动/更新与卸载均有 raw logs；每平台分别验收或明确不支持；安全审计无 secrets。
- **验证/风险**：不得把历史旧 Rust UI 产物或旧报告算当前 TSX 完成；不得以被熔断统一 check 的换命令运行替代。完整终态前不得宣称“全量迁移完成”。

## 原生层开发线程 / TSX 集成线程执行规约

1. **原生层开发线程**（当前协调线程 `e5edd147-6819-4388-bfcd-748106e69d6c`）：独占 `nshm/**` 与 `nsh-client/ext/codync-native/**` 的新实现、测试和冻结交付；对新增 list projection 仅交精确字段、缺失/截断语义、时序、预算、错误与 test source。集成者不读写其活动工作树来拷实现，不并发改原生层目录。
2. **TSX integrator**（本工作树 `codync/nsh-tsx`）：维护 app/feature adapter、UI 和独立状态；从 frozen HANDOFF/manifest/contract 核基线 parent、patch hash、变更路径、前后内容哈希、依赖顺序与 final commit。仅在精确适用时 cherry-pick 单一 native commit/阶段，不 merge 整个 owner branch；TSX adapter 另作窄 commit。
3. **契约交接**：native 初始告知或活动 branch 的半成品不等于冻结接口。字段未冻结时只实现不依赖它的部分，并在本计划记录阻断，不猜 `configureRemote`/projection 字段、不造数据、不把 TSX 实现说成 native capability。
4. **原生能力及安全**：UI 不可绕过 `FeatureClient/Session` 直接网络或文件 I/O；所有 mutate 等 terminal receipt/evidence，Unknown 不 ACK/重放/解锁；跨身份切换旧 scope 立即失效并保留原 request 回执。
5. **阶段交付**：审阅精确 diff 和 index/stage 文件后提交当前分支并普通 push；不混入 Remote audit、测试日志/截图、用户数据或其它阶段文件；遇到不可安全拆分、远端不一致或权限问题时停止该 push 并报告确切阻断，不强推/改写历史。

## 验证禁区与合法验收门槛

- 统一 `nsh check` 已达到三次且有失败；Remote 编译/测试方向三次；Connector/Webhook 目标三次；main/thread history、workflow width/drawing/collection/links 等各有自己的运行记录和预算；截图 runner 两次拒绝。具体次数与失败日志分别保存在 `nsh-tsx-status.md`、阶段报告及 `.nsh/` 原始日志。本计划不重置任何预算。
- 未获新的确切依据前，禁止运行此前停止的测试/build/check/fmt/Host/Remote/UI 方向；禁止换名、filter、fixture、包入口或统一 check 试图等价重跑。也不做生产登录、生产 Host、真实 SSH/OAuth/Webhook 或 Remote activation。
- 将来每个验证节点先静态追踪完整 test manifest/import closure/命令副作用，确认不会隐式构建被冻结的 native crate 或启动受禁 UI/Host 目标；需要视觉验收时先确认真实窗口尺寸/稳定定位可合法获得，记录实际 PNG 和进程内/系统绘制来源，再由模型查看。条件不满足则只写回归测试/静态审查并标为未验证。
- 可以完成与熔断目标不同、真实新增且不依赖受限路径的源码功能；“测试不能运行”不自动禁止实现，但缺少必要 native seam/权限/数据字段时必须停止相关功能而非猜测。

## 现有源清单与证据索引

- 官方全量逐文件基线：[`nsh-migration-inventory.md`](nsh-migration-inventory.md)。它记录 363 renderer view 文件及 shared/main/preload/assets/tools/build 范围；逐文件 checkbox 保持原始清单含义，不代表最新状态。
- 功能 ID 与原迁移验收定义：[`nsh-migration-plan.md`](nsh-migration-plan.md) 的 WIN/NAV/BOT/CHAT/THREAD/WORK/EXT/ROUT/LIB/SETTINGS/SCREEN/ISLAND/TRAY/SYS/DATA/DIST。其旧 UI/命令历史不可直接执行。
- 路由/视觉矩阵：[`nsh-ui-parity.md`](nsh-ui-parity.md)，UI-01…UI-24；有无 screenshot 需结合 runner 真实记录，不用旧截图覆盖新要求。
- 当前 TSX/native 阶段摘要：[`nsh-tsx-status.md`](nsh-tsx-status.md)；架构/owner/熔断边界：[`nsh-tsx-architecture.md`](nsh-tsx-architecture.md)。若与源码冲突，U0 负责逐 commit 修订。
- 最近相关实现：[`nsh-tsx-main-history-20261208.md`](nsh-tsx-main-history-20261208.md)、[`nsh-tsx-work-queue-20261208.md`](nsh-tsx-work-queue-20261208.md)；工作流各阶段、Connector/Webhook、Library、Remote 等详见同目录专项报告。
- **已校正的状态冲突（U0a）**：`nsh-tsx-status.md` 新增当前集成表，并将先前段落明确标为历史阶段报告；Threads 覆盖行已改为源码接入、运行未验收。原迁移计划/UI 矩阵/inventory 的入口均指向本统一计划，旧 Remote P0、先 UI 后功能、批量重跑命令不再作为当前调度指令。原始失败次数与证据未改；线程分页末轮失败且修正后未复跑，继续保留。

## 执行记录与当前门禁

### U0b 增量源码映射：Memory（只读职责核对）

本轮在 U4a.2 等待期间只核源码职责与入口，不重复既有 Memory fixture/截图审查，不勾选全量 inventory，不把文件对应关系当行为验收。对应 BOT-03 / UI-04，现有 `nsh-tsx-status.md` 的 Memory 局部证据保持原范围。

| 官方源文件 | 当前 TSX 接线点 | 已证源码职责 / 仍待验收 |
| --- | --- | --- |
| `renderer/views/bots/MemoryView.tsx` | `features/memory/MemoryPage.tsx`、`model.ts` | 官方 MemoryCard 为只读事实/笔记、Dreams、Harness 记忆展示；TSX 有分层页面与设置控件。`app/MainWindow.tsx` Memory 菜单在无 Bot 时禁用，memory 路由挂载页面并提供返回聊天入口。入口存在不代表初载/跨 Bot/Host 状态已验收 |
| `renderer/views/bots/MemoryFiles.tsx` | `MemoryPage.tsx` 的笔记行/详情，`controller.ts::openNote` | TSX 通过 `memoryFile` 读取当前笔记；没有从此映射推导文件写入能力。官方笔记内容只读，用户通过告诉 Bot 修改；不可将缺直接编辑器误列为官方基础功能缺口 |
| `renderer/views/bots/MemoryInfoSheet.tsx` | `features/memory/info.ts` 与页面说明弹层 | Harness readable/hidden/shared 说明及 Dreams 信息已有独立文本来源；未做逐字国际化/视觉 parity 验收 |
| `renderer/store/memory-store.ts` | `features/memory/controller.ts` | 官方 read methods `memory`/`memoryFile` 与 TSX 调用点对应；TSX 配置切换走既有 `updateBot`，该写操作是设置而非编辑笔记内容。Session identity、真实 Host 回执及磁盘内容仍须合法运行证据 |
| `renderer/views/bots/memory.css` | NSH 页面样式/共享组件 | 只登记样式职责迁移位置；本轮不运行 UI 或截图，不将 CSS 文件存在/缺失视作视觉通过或失败 |

尚未关闭的 U0b 工作：其它 renderer 文件/路由全量映射；Memory 原版逐状态行为和全部视觉差异未在本次审查。当前无新增 Memory 产品实现授权或 native 依赖变更。

### U0b 增量源码映射：Network 与 Usage（只读对照）

本轮只读核对官方 `renderer/views/settings/NetworkView.tsx`、`NetworkSection.tsx`、`NetworkSheets.tsx`、`renderer/store/network.ts`、`settings/UsageLimits.tsx`、`settings/UsageChooser.tsx`、`renderer/lib/usage-order.ts`、`renderer/store/bot-store.ts`，与 TSX `features/settings/NetworkPage.tsx`、`UsagePage.tsx` 及冻结 feature contract。没有改产品代码或运行验证。

| 官方职责 | TSX/冻结合同对应 | 结果与依赖 |
| --- | --- | --- |
| Network 按 managed computer 分节；master/managedStore membership 去重；网络事件刷新投影；提供恢复、成员提升/移除、规则/access/session/cloud assistant 等管理界面 | TSX 当前是单一 FeatureClient 网络列表；合同只列 `networkView/networkCreate/networkJoin/networkInvite/networkLeave` | 基础列表/创建/加入/邀请/离开已接线。多 computer 管理及 recovery/promote/remove/rules/access/session/cloud assistants 无精确动作和可信多 Session roster；不猜 endpoint、不绕原生会话模块，标记 U8 依赖阻断 |
| 创建/加入提供 Public/Private/自建 relay 选择；自建 relay 地址必填；回车可提交；一次性邀请可刷新并展示过期；recovery code 仅显示一次，用户确认保存后清除 | U8f 新增三种 connector choice、自建 relay 地址必填、单行字段回车提交、邀请重新生成与有效请求身份门控；继续复用既有 mutation contract | 官方 `connectorFor` 只要求自建 relay 地址非空，并不做 URL 格式校验；不虚构更严格校验。unknown/rejected 更新不会展示旧邀请为新结果；回执/Host/视觉仍未运行验收 |
| UsageLimits 保留 Host 首次 provider 顺序和已见读数，按 Host services 排序；展示多 login profile、窗口 label/text/percent/reset、过期状态 | TSX 显示 providers/loginProfiles/windows、text/percent/reset、stale/error 与显式 refresh；read failure 保留现值 | 原生 `schema.rs::read_value("usage")` 保留 providers/services 内字段。静态确认 TSX 忽略官方 UsageWindow.label，只读 name/title/id；failedAt 的判断也未遵循“有旧读数且 failedAt 非 null”。转 U8a 窄修复；Provider 图标/动效未审 |
| UsageChooser 用 Host `services` 列 provider（含暂无读数）；shown 和排序分别写 `setUsageShown/setUsageOrder`；支持拖动、键盘上下移动，并在写入时保留 pending order | TSX 使用 service 清单、Switch、上/下移按钮和指针拖动；拖动沿既有 `setUsageOrder` 冻结动作提交 | U8e 已补纯 TSX 拖动排序及取消/预览门控，静态接线待验收；仅保留“service 无 usage 时列表编辑空态”等其它未核差异为待审，不再把拖动列作未实现。本源码映射不是运行或 UI 验收 |

**节点判断：**Network 高级管理受原生动作/多 Session 阻断；Usage 拖动交互是后续可单独评估的纯 TSX 差异。U0b 全 renderer→route crosswalk 继续进行；此源码映射不等于产品验收。

### U0b 增量源码映射：Computers 路由（只读对照）

本轮只读核对官方 `renderer/views/settings/ComputersView.tsx`、`parts.tsx` 与 TSX `features/settings/ComputersPage.tsx`、`app/MainWindow.tsx`、`app/remote.ts` 及 Remote contract。没有改产品代码、运行验证或访问 Host/账户。

| 官方职责 | 当前 TSX/合同对应 | 结果与依赖 |
| --- | --- | --- |
| 显示本机 Host 状态/版本并提供连接或刷新 | `ComputersPage` 展示 `online/hostStatus`、`hostVersion`、`fault`，分别调用既有 `store.connect()/refresh()` | 本机基础路径已有明确接线；源码对照未发现本轮可安全修正的行为差异。此结论不代表连接或恢复经过运行验收 |
| 管理 Over SSH：SSH config 发现、profile 增删改、状态/host-key/安装流程、连接的远程电脑 | TSX 只显示未接入说明并导航到 Remote；`MainWindow` 注入 `unavailableRemote`，其读操作报未接通、写操作返回 `notSent`。Remote contract 虽描述 SSH action/type，但当前页面没有活跃 session adapter | SSH 管理依赖真实 Remote session 初始化与冻结 native bridge；不能把类型声明视为可调用能力，也不能从 TSX 伪造 SSH 结果。Remote 保持禁用，本轮不扩接线 |
| 管理本机/SSH 电脑的 Codync Cloud、账户成员、授权设备、配对、访问请求与语音等 | 当前 Remote 页面明确尚未接通账户、SSH、Cloud、手机配对；Computers 页面将这些能力标为未接入 | 依赖可用 Remote lifecycle、可信 managed/computer 投影及各 mutation terminal receipt；部分类型存在不代表底层支持或已授权启用。等待精确 native 接口和 Remote 解禁授权 |
| 显示账户中的其他电脑并刷新/移除旧或非托管电脑 | TSX 无活动账户电脑读取；Remote overview 类型含 `computers`，但没有活动读取 | 依赖账户身份、可信账户电脑投影和安全移除预览/回执；不从 Network 列表或其它 Bot/Host 状态推导 |
| 本机标题名称随平台显示 “This Mac” 或 “This computer” | TSX 标题固定为 “This Mac”；官方用 `parts.tsx` 的 `window.codync.platform === 'darwin'` 判断 | 存在条件性文案差异；当前 Computers TSX/AppStore 没有使用平台字段，尚未核实公开 NSH 声明能否直接提供该值。将其列为低风险路由差异待核现有生成声明，不在本轮造平台接口或改标签 |

**节点判断：**U0b Computers 路由源码映射已完成；除本机 Host connect/refresh 外，官方核心扩展能力都落在当前明确禁用的 Remote session 边界，缺少可安全独立实现的活跃契约/能力。本轮无代码改动、无测试/build/check/fmt/Host/Remote/UI 验收；Remote 继续禁用。该映射不等于 Computers 产品验收完成。

### U0b 增量源码映射：Settings 主路由

本轮只读对照官方 `renderer/views/settings/SettingsView.tsx` 的页面定义/`GeneralSettings`，TSX `features/settings/SettingsPage.tsx`、`app/preferences.ts` 与 NSH 0.8 生成声明。发现两处可直接依据平台能力修复的标签：官方以 `window.codync.platform === 'darwin'` 区分本机名称；TSX 生成声明 `nsh-client/.nsh/types/process.d.ts:67` 明确 `process.platform` 返回 Rust OS 名（`macos/windows/linux`），因此按 `process.platform === 'macos'` 将 Computers 卡片标题与 Settings 本机分组统一为 macOS “This Mac”、其它平台 “This computer”。未新增平台接口。

| 官方 Settings 页面/行为 | TSX 入口/状态 | 对照结果与依赖 |
| --- | --- | --- |
| General：Account、Appearance、Language、Chat、System、Privacy、Hidden Bots、Support | `SettingsPage` 的 `general` section | Appearance、Bot 分组偏好、回复通知/活动浮窗、登录启动与 Hidden Bots 已有接线；Support 的官方帮助/问题反馈/移动版 HTTPS 链接本阶段已接 `openUrl` 并展示打开结果。Account/sign-in 依赖禁用的 Remote；Language 只有 `zh/en` 本地偏好且当前仅传给 Routines，不足以承诺全 App 切换；文本大小字段仅存在于偏好类型、无应用消费；usage icons/agent logos/thinking details 未在本客户端形成完整偏好+消费路径；System/Privacy 中的 Dock、analytics、语音快捷键等依赖尚无当前 TSX 调用能力。 |
| Computer access、Voice chat、Updates 子页 | Settings 左侧 `access`/`voice`/`updates` | Access/Voice 当前为明确缺失说明；Updates 接 `UpdatesPanel`。尚未逐项对照官方授权规则、语音引擎和更新生命周期，不能把这些子页计入本次完整审查 |
| Computers & devices、Network、Usage 原为独立 rail entry | `ComputersPage`、`NetworkPage`、`UsagePage`，不在 Settings 子侧栏 | 本计划已有各自 Computers、Network/Usage crosswalk；不重复审查 |

**节点判断：**Settings General 与侧栏入口的静态映射完成；此前修复了有来源的平台标签，本阶段补入现有 NSH `openUrl` 支持的官方 Support 链接。偏好缺失项没有完整效果消费链或需要 Remote/native 能力，不伪造控件。未运行测试、构建、check、Host、Remote 或 UI；UI、链接外部打开状态和真实平台标签仍未验收。

### U0b 增量源码映射：Routines 列表状态摘要

本轮只读对照官方 `renderer/views/routines/RoutinesView.tsx`、`routines/routine.ts` 与 TSX `features/routines/RoutinesPage.tsx`、冻结 `feature-contract.md` 的 `routines` read 条目；不重复 U6a Follow-up 时间 formatter 的实现审查。

| 官方行为 | 当前 TSX 行为 | 结果与依赖 |
| --- | --- | --- |
| Routine 列表第二行优先显示 active run 状态；否则显示 schedule error、最近 failed/interrupted run 状态，最后退回排程描述（`summary`/`runLabel`/`scheduleLine`） | 卡片显示 `triggerDescriptions`、`instruction` 和 `lastError`；列表代码未读取 `listing.value().runs` 或构造运行摘要 | 是可见行为差异。补查已集成 `nshm/src/bridge/features/schema.rs::read_value` 确认 `routines/runs/followUps` 原样保留，`reads.rs` 交付该 value；官方 `RoutineListing/Run` 与列表按原顺序 find 提供语义依据。此前仅依据文档表格简略就标 native 阻断不准确；此项可通过现有读取实现纯 TSX 摘要，不需新增原生接口 |
| 官方在 Routine 区域提供 Follow-up 列表与取消、Routine 开关、点行编辑/新建，并以同一 listing 载入 Runs | TSX 提供 Follow-up、enable、新建/编辑/运行/删除/Webhook 操作及显式刷新；Follow-up 文案已由 U6a 对照 | 列表与编辑的入口已有实现；其正确性、更新频率/事件行为和真实 Host 结果未在本轮验收。保留单独的运行验证门禁 |

**节点判断：**Routine 列表入口静态对照已补充，状态摘要是现有数据可支持的纯 TSX 差异（纠正 `4a0a4e1` 的 native 阻断判断），已转 U6b 静态接线；没有新增接口或运行测试/build/check/Host/UI。完整 Routines route 仍未审完，尤其编辑器各触发方式与空/加载/错误/离线状态尚未逐项映射。

### U0b 路由覆盖清单（当前源码映射范围）

该表追踪路由/入口级源码对照，不代表对应产品功能已验收；“已审”只覆盖备注中列出的行为范围。官方入口以 `official-electron/apps/desktop/src/renderer/` 为准，TSX 以 `nsh-client/src/app/MainWindow.tsx` 与页面实现为准。

| 官方原版入口 | 当前 TSX 映射 | U0b 状态 / 边界 |
| --- | --- | --- |
| `ChatWindow` / `BotRoster` | `MainWindow` 的 Bots/聊天入口与注入的 `ChatPage` | 本轮完成入口/命令静态映射；主聊天发送/历史另有专项记录。多窗口命令、系统提示/权限、独立窗及全局快捷键仍依 NSH desktop seam/未审路由，不等于全入口 parity |
| `ThreadsPage` | `MainWindow` + `ThreadList`/`ThreadTools` | 已审列表分组/排序、工作线程与队列动作的相关源码范围；运行和视觉未验收 |
| `WorkflowsView` | `WorkflowsPage`、`WorkflowCanvas`、`WorkflowRuns`、pins | 本轮完成页面职责映射；聊天伴随画布、自动保存/运行实时状态及全局窗口行为仍有差异/待核。复杂画布验证受既有熔断限制 |
| `settings/ComputersView` | `ComputersPage`；账户/SSH/Cloud 的禁用 placeholder 在 `RemotePage` | Computers crosswalk 已审；本机标签已按平台声明修正。Remote 能力仍禁用、依赖缺口不算实现 |
| `settings/NetworkView` | `NetworkPage` | 已审基础列表/创建/加入/邀请/离开与原生阻断；不含全视觉和真实服务验收 |
| `settings/UsageLimits` / `UsageChooser` | `UsagePage` | 已审 read/order/shown 与 label/旧读数；拖动交互未审/未接 |
| `settings/SettingsView` | `SettingsPage`、`UpdatesPanel`、`ComputersPage`/`NetworkPage`/`UsagePage` | General 已审；本轮完成 Access/Voice/Updates 子页映射。Access/Voice 目前明确说明尚未接入；Updates 有手动 NSH 更新流程，但无官方自动检查/下载偏好映射。Account 等缺项见 Settings 主路由记录 |
| `bots/MemoryView` / `MemoryFiles` / `MemoryInfoSheet` | `MemoryPage`/model/controller | 已审只读职责与入口映射；运行/视觉未验收 |
| `routines/RoutinesView` / `RoutineEditorView` | `RoutinesPage` 内列表与 `RoutineEditor` | Follow-up/摘要已审；本轮完成编辑器字段和 schedule preview/save 映射。文件夹 picker 缺 OS picker seam；其余仍待真实 Host/UI 验收 |
| `marketplace/MarketplaceView` 及子页 | `ExtensionsPage`、Connector/Source 编辑器、OAuth/登录动作 | U5.1 已静态接入显式 `curated` 投影资格；本轮 U6h 增加已安装 Connector/Skill 汇总。多 computer picker 与凭据管理等仍依赖独立数据/能力；catalog 加载和实际认证仍待运行验收。认证只由用户显式 action 发起 |
| `chat/DetailsPanel` 的 `LibraryView` / `ArtifactView` | `App.tsx` 注入的 `LibraryPage`，Bot 菜单及 `conversation.openArtifact` 可达 | 已审数据/操作映射与入口差异：详情 pane 映射为 TSX 顶层 page；contract 约束存在。真实 Host/文件/UI 未验收 |

**未覆盖的非页面入口：**`ChatWindow` 的搜索已按当前列表实现 SearchPalette 静态/隔离接线（见本计划 U0b 搜索入口记录）；顶栏/菜单、独立窗口、Sheets/Dialogs、权限/更新/账户提示和其余全局快捷键仍未形成完整入口清单。后续按原版 source entry 逐项映射，不重复已标记的局部对照，也不以页面列表代替文件级 inventory。

### U0b 增量源码映射：Extensions、Workflows、聊天入口、Settings 子页与 Routine 编辑器

本轮基于官方 desktop renderer `MarketplaceView.tsx`/marketplace 子页、`WorkflowsView.tsx`、`ChatWindow.tsx`/`chat/ChatView.tsx`、`settings/SettingsView.tsx`、`routines/RoutineEditorView.tsx`，对照当前 TSX 页面及冻结 `feature-contract.md`/`chat-contract.md`。只做源码审查和一项有确切字段依据的 Extensions 列表修正；未运行测试、build/check/fmt、Host、Remote 或 UI。Remote 仍禁用，受保护未跟踪目录未改。

| 官方范围 | 当前 TSX / bridge 对应 | 静态结论、差异与边界 |
| --- | --- | --- |
| Extensions：Agents、Connectors、Skills、Logins/Credentials、catalog、安装/移除、登录和连接状态 | `MainWindow` 的 `extensions` 路由 → `ExtensionsPage`；使用 `hello.backends`、`connectors`、`skills`、`credentialLogins`、`marketConnectors`、`marketSkills`、`skillDetails` 与受限 mutate | U5.1 已将 Agent 资格按 `available || installed === true || curated === true` 静态接线，缺失 curated 不满足该分支；U6h 增加已安装 Connector/Skill 汇总。Agent 登录为 `agentAuth` 显式 mutate，合同说明可能解锁 vault 并恢复待回复，页面不能自动调用；已保持按钮触发。多 computer chooser、凭据管理和实际 catalog/认证生命周期仍未运行验收。 |
| Workflows：列表/编辑、画布、版本、运行、伴随聊天/布局、运行进度 | `WorkflowsPage`/`WorkflowCanvas`/`WorkflowRuns`/`WorkflowPins`；合同含 workflow read/mutate、revision 与 run/step 接受回执 | TSX 已有图/脚本编辑、保存、撤销重做、版本预览/恢复、手动运行与运行页；官方有与工作流同屏的 Bot 聊天、自动保存/持续运行状态及恢复跟随等入口逻辑，TSX 当前以独立编辑页和显式保存为主。不可把 action accepted 当 run 完成。工作流视觉/交互验证方向已熔断，本轮不调整复杂画布或换入口重测。 |
| ChatWindow/BotRoster/ChatView：入口路由、Bot roster、对话、Thread 切换、搜索/刷新、聊天命令与窗口事件 | `MainWindow`、`App.tsx` 注入的 `ChatPage`、`conversation.ts`、`ThreadList`；ChatPage 接现有 Conversation/session 与 `chat-contract.md` | 主聊天、线程目标、查找/刷新、附件/共享文件等核心区域已有 TSX 接线与专项状态记录；官方 `ChatWindow` 另监听 openBot/openAlert/reviewApprovals/refresh/stopBot/setRemoteScreen/sendMessage 等 desktop window commands，并控制 Host/Computer、welcome/access/modal 生命周期。当前单窗口 shell 未形成这些官方 desktop command/多电脑路径的完整映射；不能因页面可打开宣称完整入口等价。需逐个对照公开 NSH desktop 声明和真实 command source，不造自定义事件或直接 OS/Host IO。 |
| Settings 子页：Computer access、Voice chat、Updates | `SettingsPage` 的 `access`/`voice`/`updates` 子页与 `UpdatesPanel`；本机平台文案按 NSH `process.platform` 映射 | Access、Voice 当前是明确的“尚未接入”说明，未展示无来源的系统权限/通话控件。Updates 已用 `nsh/updater` 提供手动检查、下载、安装重启与错误/进度；官方 `UpdateSettings` 另有自动检查/自动下载偏好、上次检查/版本和更新服务状态，TSX 未映射这些官方偏好及自动流程。若 NSH `0.8.0` 声明/发行配置不能提供同一语义，保持缺失说明，不以本地偏好冒充 updater 状态。 |
| Routine editor：字段、触发器保留/替换、计划校验、预览、folder、timeout、保存/删除/试运行 | `RoutinesPage` 内 `RoutineEditor`；`routineSchedule` read、`saveRoutine` mutate，`routineWebhook` 单独一次性 seam | TSX 具备异步读取原 triggers、Host schedule preview/校验、cron/interval/once/webhook/保留原排程、name/instruction/timeout/folder 文本编辑及身份 fenced 保存；官方编辑器提供 OS FolderPicker、规范时区选择/区域化字段、⌘S/Ctrl+S、busy/offline/retry、试运行/删除和 webhook URL/key 生命周期。列表层另有 run/delete，不能据此说编辑器完整等价。Folder 字段合同允许传路径，但这不等于系统目录选择能力；不把自由文本说成 Picker。Webhook secret 只在专用结果显示、不能进入一般 read/poll。 |

**本轮实现复核：**`a39a13f` 初次接线的 `curated` 分支并无生效契约：native hello sanitizer 在 `nshm/src/bridge/features/schema.rs` 只白名单输出 `available`/`installed`，故该属性到不了 TSX。现已收窄实现为 `available === true || installed === true`，搜索条件不变；对官方的 curated-only Agent 保留明确依赖阻断。这个结论来自官方谓词与 native 字段白名单静态对照，不需要也没有运行测试；不能把静态证据说成运行验收。

**本阶段实际补齐：**Settings General 的 Support 区按官方 `SettingsView.tsx` 三个 URL（Help & documentation、Report an issue、Get Codync for mobile）接 `nsh.openUrl`；逐个显示 `opened` 成功/未处理或 capability 拒绝，不伪称浏览器一定打开。URL 固定为官方 HTTPS 地址，不接收任意输入，无 Host/native 操作。只做静态调用/声明核对及 `git diff --check`，链接和 UI 未运行。

**U0b 逐项状态：**本轮五组 renderer 路由源码 crosswalk 已完成（仅审计交付）；这不代表对应产品路由验收完成。跨 computer catalog、Workflows 伴随聊天/实时状态、ChatWindow desktop commands、Settings access/voice/自动更新、Routine 系统 FolderPicker 均为具体依赖阻断；Extensions curated 投影与已安装汇总已静态接线待验收。其余列明的 NSH 接线只标“已接线待验收”。U0b 全 renderer 文件清单仍进行中；既往已审 Library、Routine Follow-up/summary、Computers、Network/Usage 等不重复计算。

### U0b 增量源码映射：Library 入口

本轮只读核对官方 `chat/DetailsPanel.tsx`/`library/LibraryView.tsx`/`ArtifactView.tsx`，TSX `App.tsx`/`MainWindow.tsx`/`conversation.ts`/`features/library/LibraryPage.tsx`，以及 frozen native `contract.md`/`chat-contract.md`。确认正式 `App.tsx` 始终把 `LibraryPage` 传入 `MainWindow.library`；`props.library` 可选仅是可复用 shell 的 prop 型态，正常产品入口不是 placeholder。

| 官方原版入口/行为 | TSX 映射 | 结果与边界 |
| --- | --- | --- |
| DetailsPanel 的 `library` pane（Host 有 Library 能力时出现）；列当前 Bot 的 artifacts/shared files/user attachments，并按日分组；`ArtifactView` 覆盖聊天显示最新版本，支持安全 rename/share、artifact reply | Bot 操作菜单进入 `MainWindow` 顶层 `library` page；聊天 artifact card 通过 `conversation.openArtifact` 设置目标并切页；`LibraryPage` 展示 artifacts/files/attachments、日期分组、筛选、预览/打开、标题编辑与产物消息 | 核心数据与操作路径已有 TSX 映射，入口布局不同（详情面板 pane → 顶层 page），不构成缺实现证据。正式 `App.tsx` 已接入；不以 `MainWindow` 的可选回退 Empty 推导产品不可用 |
| 官方 Library 读列表与版本/文件内容、rename | `contract.md` 的 `{botId}` `library` 与受限 `readArtifact/readUpload/readFile`；`chat-contract.md` 的 `renameArtifact`；TSX `LibraryStore`/`io.ts` 校验身份、版本与内容完整性 | contract 对具体操作和大小/Hash边界有约束，TSX 映射已存在；真实绑定与 Host 行为仍未运行验收 |
| `ArtifactParts.artifactShareItems` 的 Save as HTML/Open in browser；`LibraryView.FileRow` 的 save/cancel 下载 | Artifact HTML 保存、Bot FileRow 保存、Artifact 系统打开均已由当前 TSX/native seam 接线；Viewer 内部链接仍 fail-closed | Artifact 保存回执不回显 size/SHA/target；TSX 比对 method/session/request/generation/Bot/Artifact ID，不宣称目标内容 receipt 已验证。Native 内部执行 5 MiB、完整 SHA、取消/原子提交。Bot FileRow 保存按 exact loaded entry/file 资格、20 MiB、384 KiB chunk 和完整 SHA；目标路径不暴露 TSX。Artifact `open_path` 仅证明系统接受派发，不证明浏览器启动/页面加载。真实 Host、系统 picker/default-app 与 recent-user-gesture Viewer link fence 分别待验收/待独立 runtime 能力，不用 `data:`/`file:` 伪造 |

**节点判断：**Library 路由与三个 Artifact/FileRow OS action 均已接线；Bot FileRow 保存/Open in browser 不再属于缺少 native seam 的阻断。其余 focus/Escape、版本刷新与视觉细节未逐项验收；真实 Host/系统 picker/default-app/文件系统/完整 UI 与正式发行仍未验收。Artifact Viewer 内部链接的手势限制仍保持 fail-closed，详情面板布局差异仅登记，不宣称 UI parity。

### U8a — Usage 窗口名称与旧读数状态

- **状态**：静态接线待验收；由本轮 U0b 源码对照确认的独立 TSX 字段遗漏已修正，无新增原生依赖。
- **范围**：按官方 `usage/usage-model.ts::windowTitle` 使用 `UsageWindow.label`（5-hour→Session、Weekly · model→model）；按 `usage-logins.ts::isOutOfDate` 仅在 failedAt 非 null 且 windows 非空时标识旧读数。修订已有 fixture 使用真实 label 字段。
- **前置**：已读冻结 `usage` global read 合同与 `schema.rs::read_value`；providers/services 保留对应字段；无新 API、凭据、Host/Remote 操作。
- **完成定义**：默认/命名 login 均显示官方窗口名称，旧读数提示不误报“没有读数”的情况；原始结果与 percent/text 保持；新增回归源码准确覆盖此差异。实现使用 `settings/usage-model.ts` 与现有 `UsageWindows`，不改 FeatureClient 或原生协议；Session 在当前中文界面显示“会话”，缺 label 的旧 fixture name/title/id 兼容保留。
- **验证/风险**：仅静态审查和 diff check；全部 test/build/check/fmt/Host/UI/截图禁令继续有效。新增2项回归源码写入原有 `tests/domains/Domain.test.tsx`，修订已有 Usage UI 用例与 fixture 使用真实 label，全部执行 0，不换入口；真实 UI 待授权验收。拖动、实时 usage event、resetText/时区格式、provider 图标不在本窄阶段内。

### U6a — Routine Follow-up 时间文案

- **状态**：静态接线待验收；U0b 对照确认为独立 TSX 原版语义差异，无原生依赖。
- **范围**：翻译官方 `routine.ts::followUpLine`：到期/正在等候写“即将跟进”，同一当地日期只写时间，不同日期写区域日期+时间；使用应用选择语言与系统语言地区/时区格式。
- **前置**：Follow-up 已由 `routines` read 合同投影；遵循 NSH 0.8 `localeSettings()` 的响应式地区/时区规则及其官方 `device-and-environment.md`。
- **完成定义**：页面有源跟进事项时按当前时间/系统区域显示；纯 formatter 用例覆盖到期、同日、跨日；既有隔离 Routine 页面用例带真实 followUps projection。
- **验证/风险**：新增1个 formatter 回归与既有 Routine 页面用例/fixture 修订源码，未运行任何 test/build/check/fmt/UI/Host；对跨午夜/系统区域仍待合法运行验收。没有增加翻译服务或 API。

### U6b — Routine 列表运行摘要

- **状态**：静态接线待验收；使用已集成的 `routines.runs`，没有原生协议变更。
- **范围/来源**：`RoutinesView.summary` 与 `routine.ts::runLabel/isActiveRun`。`features/routines/summary.ts` 按原返回顺序寻找该 Routine 的 active run（pending/starting/running/recovering）；无 active 时先显示排程错误，再显示最近 failed/interrupted，最后回退 triggerDescriptions。不按客户端时间重新排序 runs；pending 的 notBefore 按原版区分将来重试时间、正在重试、普通排队。
- **接线**：`RoutinesPage` 卡片第二行使用摘要；保留已有指令与原始 lastError。沿用现有页面中文显示与系统时间格式，不冒充全应用国际化完成。
- **完成边界**：U6b 只处理当前成功读取的列表数据；官方每次读取结束后间隔3秒载入的差异由后续 U6e 静态接线，不宣称运行状态实时同步已验收。完整编辑器/运行记录详情不在此窄阶段范围。
- **验证**：仅源码对照与 `git diff --check`，没有测试、build、check、fmt、Host、Remote 或 UI 运行；产品行为与视觉未验收，既有熔断不变。

### U6c — Routine 编辑器保存快捷键

- **状态**：已接线待验收；独立 TSX 修改，未新增 Host/native 接口。
- **官方行为/实现**：官方 `routines/RoutineEditorView.tsx` 在编辑器开启期间支持 ⌘S/Ctrl+S 并调用同一 `save`；NSH 0.8 `nsh/index.d.ts` 的 `keymap.bind` 支持 `mod+s`（Apple 平台 Command、其他平台 Control），且在组件生命周期内自动清理。
- **TSX 处理**：`RoutinesPage.tsx::RoutineEditor` 将 `mod+s` 绑定到现有 `save()`；复用已存在的 Bot 身份、排程校验、timeout/name/instruction 校验、mutation/receipt 与 saved callback，不绕过禁用条件或新增副作用。快捷键只在 editor component 存活时有效。
- **验证/风险**：仅核对官方源码、NSH 0.8 生成声明和既有 save guard；没有运行键盘/UI/测试/build/check/fmt/Host。binding 冲突及实际跨平台焦点行为待合法 UI 验收，不能称快捷键已运行验证。

### U6d — Routine 初载失败恢复与保存门控

- **状态**：静态接线待验收，接续 U6 编辑器基础路径；不是再次路由映射。源码基线 `8c2c056a4ab6961ccaa2bc6502afcf913931e6f1`；提交 `d160da7f602b153c8f924fe682d3e5e6775de019` 已推送。
- **实际阻断**：初次 `routineSchedule({triggers,timeZone})` 失败后，原重试按钮调用 `{draft}` 校验，不能将 `loaded` 恢复为 true；即使校验默认草稿成功，按钮仍不可保存。U6c 快捷键调用的 `save()` 又未检查 loaded，造成按钮与快捷键门控不一致。
- **官方依据与既有契约**：`RoutineEditorView.tsx::loadSchedule/checkSchedule/canSave` 区分初载重试与编辑校验；冻结 `feature-contract.md` 已允许两种 `routineSchedule` read 和 `saveRoutine` action，无需原生增量。
- **实现**：未载入时显示加载/失败说明，不让默认排程当作原排程编辑；显式“重试加载排程”重新使用原 triggers，保留名称、正文等输入。已载入后的校验重试使用当前 draft；旧 draft 的迟到成功/失败不替换当前预览，未校验/失败时不展示旧摘要。保存按钮及 `mod+s` 共用 `canSave`，检查 loaded、身份、校验结果、必填字段和 mutation pending/Unknown/offline 门控。保存错误单列，不把它伪装成排程重试。
- **验证**：仅源码静态审查与 `git diff --check`；原有 Domain fixture 新增一次性初载失败场景，新增1项回归源码覆盖同一编辑器重试、保留文本、提交 Host 返回的17点排程而非默认9点，执行0。测试/build/check/fmt/Host/Remote/UI/截图禁令保持；绑定、键盘与真实 Host/UI 均未验收。

### U6e — Routine 列表持续更新

- **状态/范围**：实现与既有接口静态对齐；运行验收仍待门禁解除。基于 `d160da7f602b153c8f924fe682d3e5e6775de019`，补 Routine runs/排程/跟进列表只能手动刷新的实际差异，不扩编辑器或认证能力。
- **原版依据**：`official-electron/apps/desktop/src/renderer/views/routines/RoutinesView.tsx:61` 的 tick 在 `await load()` 后以 `setTimeout(tick, 3000)` 再读，切 Bot/卸载取消。读取失败保留已有列表并显示错误，下一个 tick 继续读取。
- **既有接口/实现**：沿用 `createRead(client, 'routines', {botId})` 与已冻结 `routines` read；NSH 0.8 `effect`/`cleanup` 根据 Bot、online、loading 安排一次性 timer。读取进行中不发轮询；读取结束后等待3秒，手动或 mutation 后 refresh 会重新开始等待；离线/切 Bot/卸载清理 timer，回调再核原 Bot。原 createRead generation/disposed fence 与失败保留逻辑不改。仅读列表，不重发 mutation、不清除 Unknown、不将列表变化当动作回执。
- **owner/验证**：仅 TSX 页面、原有 Domain fixture/test 与本计划；没有原生协议变化。新增1项回归源码覆盖后台 follow-up 内容变化无需手动刷新即被下一次读取显示，并确认未发 mutation，执行0。只做源码静态审查及 `git diff --check`；不运行测试/build/check/fmt/Host/Remote/UI。计时、切目标/卸载和真实 Host 行为仍待合法运行验收，不能称实时同步已通过。

### U6f — Routine 编辑器原排程保留语义

- **状态/范围**：静态接线待验收；源码基线 `f7f6f7264a06f1a8a731f08c5a6e7dc23fb90371`。修复表单暴露官方不支持的 interval/once 编辑模式，并保留 Bot 已设置的非 cron/Webhook 与多触发器排程。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/routines/RoutineEditorView.tsx` 的 `keepsOriginal/options/loadSchedule/triggerFields`：只提供 Schedule、Webhook、符合条件的 Set by bot；任何不是 cron/webhook 的已载入 schedule kind 归到 keep，默认详情使用当前 Routine 排程描述，不把原始触发器编辑成新字段。
- **实现映射**：TSX 在 hydrate 时将非 cron/webhook kind 归一为 `keep`，只有已有 Routine 且触发器为多个，或单个非 cron/webhook 类型时才展示“由 Bot 设置”；选项限 cron/webhook/keep，删除无官方入口的 interval/once 表单。仍经 `routineSchedule({draft})` Host 校验并将返回的原 triggers 用现有 `saveRoutine` 送回，不猜测或转换 interval/once 字段。
- **owner/验证**：仅 TSX Routine 页面、Domain fixture/test 与计划文件；新增1项回归源码表示 interval 类型以原排程保留且不显示 unsupported editor kind，执行0。仅静态审查与 `git diff --check`；测试/build/check/fmt/Host/Remote/UI仍不运行，真实保留/保存及视觉未验收。

### U6g — Follow-up 取消直接执行

- **状态/范围**：静态修复待验收；基于现有 `routines` read 与 `cancelFollowUp` mutation contract。官方 `RoutinesView.tsx` 的取消按钮直接调用动作，而 TSX 额外弹确认，并复用 Routine 删除的“删除”确认按钮文案。本节点只移除非官方的二次确认，不改变 payload、Bot 目标、mutation pending/Unknown 门控或列表刷新。
- **实现**：`RoutinesPage::act` 仅对 `deleteRoutine` 保留破坏性确认；`cancelFollowUp` 按官方直接执行既有 `{botId,id}` mutation，结果仍由 `createMutation` 处理。Routine 删除确认与目标变化复核保持不变。
- **验证/边界**：静态对照官方 action、冻结 `feature-contract.md`、`schema.rs` 既有 `{botId,id}` contract；`git diff --check` 通过。测试/build/check/fmt/Host/Remote/UI 均未运行，真实取消回执和 UI 未验收，不把直接调用视为运行验收。

### U6h — Extensions 已安装汇总

- **状态/范围**：TSX 模块实现待验收；本轮在 `ExtensionsPage` 增加官方 Marketplace “Connectors & skills”汇总入口，集中显示 Host 当前已安装 Connector 与 Skill；不改 native、Remote 或网络/Host API。
- **契约/行为**：仅通过冻结 global `connectors`/`skills` reads 取公开 metadata；Connector 登录状态只显示合同提供的 `auth/canSignIn`，登录仍走现有显式 OAuth consumer，Skill 说明仍走现有 `skillDetails` read；删除复用既有 `removeConnector/removeSkill` mutation 和 Unknown/pending 锁。汇总中的删除成功后刷新当前列表及汇总读取，不将安装状态推断为 Bot 已启用或认证成功。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/marketplace/MarketplaceView.tsx::InstalledView` 展示已安装 Connector、Skill、Connector 登录入口、Skill 说明与移除操作。
- **验证/风险**：`nsh test tests/connector-webhook/Capabilities.test.tsx --target macos` 15/15 通过，新增 UI 用例验证 Connector/Skill 汇总能读取并分组；`nsh build --out .nsh/out-u6h` 成功（Rust 4 crates、App bundle）；`nsh check` 退出 1，诊断分布于既有 `store.ts`、BotEditor/advisor、chat receipt、Usage、Workflow、fixture 与 official-electron TS 配置，本次 `ExtensionsPage` 与专项测试文件无诊断。没有运行 Host/Remote；真实 Host 读数与视觉仍待验收。

### U8b — Usage 读数列表遵循 Host 服务顺序

- **状态/范围**：静态接线待验收；源码与远端基线均为 `4d6b6a68d4fea4d3ff7ed0de62eb1b0c68517ef9`。本轮从已有 Usage 排序候选中确认基础显示差异：上下移动已调用 `setUsageOrder`，但读数列表直接消费 `providers`，没有按返回的 `services` 顺序排列。本节点仅修复读数顺序，不扩原生、拖动或系统能力。
- **原版依据**：`official-electron/apps/desktop/src/renderer/views/settings/UsageLimits.tsx::useProvidersSeen` 按 `services.findIndex(id)` 排序，未列入 services 的 provider 排在其后、沿首次出现顺序；同 ID 的新读数替换旧值。`Reveal.show` 只依据当前 `usage.providers` 成员，不能从 `services.shown` 再过滤或凭 service 创建暂无读数的 provider 卡。
- **实现/契约**：`usage-model.ts::createUsageProviderList` 保留页面内首次出现次序，只输出本次 providers 中的条目并使用最新读数；读取状态变成 null 时清空局部缓存。`UsagePage` 用 NSH 0.8 官方 `computed` 在读取值变化时派生列表。冻结 `usage` read 已保留 providers/services，不需任何新字段；原 `setUsageOrder`、mutation terminal/Unknown 门控和显式刷新不改。
- **验证与完成门槛**：已读 NSH 0.8 reactivity 文档、生成声明及官方源码，静态审查和 `git diff --check`；原 Domain 测试文件新增3项模型回归源码（服务顺序/成员、首次出现/读数替换、清空重置），执行0。没有运行测试/build/check/fmt/Host/Remote/UI，未声明真实排序、保存或视觉验收。后续需在合法门禁解除后核 Host 排序回读与页面显示；拖动仍是独立未实现交互，本阶段不以普通 mouse move 替代官方取消/失焦生命周期。

### U8c — Usage 配置区无读数提示

- **状态/范围**：静态接线待验收；仅补官方 UsageChooser 中已开启服务无任何账户读数时的说明，不扩服务/Host 接口或配置行为。
- **官方依据与实现**：`official-electron/apps/desktop/src/renderer/lib/usage-order.ts::hasNoReading` 只对 `shown` 服务判断，并检查同 ID provider 的默认登录和所有 `loginProfiles` 是否至少有一个 window。TSX `usage-model.ts::usageHasNoReading` 与之相同；`UsagePage.tsx` 在对应服务行显示“尚无读数”。已关闭服务不显示该提示，profile 有读数即可视为有读数。
- **验证/风险**：沿用已读 `usage` projection 的 `providers/services` 字段和 NSH 0.8 `Each/If/Text`；新增1项纯模型回归源码覆盖无 provider、空 profiles、默认登录读数、profile 读数及关闭服务，执行0。仅静态审查/diff-check；测试/build/check/fmt/Host/Remote/UI不运行，配置区真实外观与Host数据仍待验收。

### U8d — Usage 重置时间与文本回退

- **状态/范围**：静态接线待验收；parent `81b51ee24035ec67c5b1a7e122411ff509a73730`。推进 U8a 明列尚未移植的重置时间行为：此前只展示真值 `resetsAt` 的绝对时间，只有 `resetsText` 的窗口没有任何重置说明。本节点只消费现有读数，不新增服务调用、计时器或事件契约。
- **官方依据/合同**：`official-electron/apps/desktop/src/renderer/views/usage/usage-model.ts::parseReset/resetDate/untilText/resetDescription` 和 `settings/UsageLimits.tsx::WindowLimit`；`shared/models.ts::UsageWindow` 定义 `resetsAt/resetsText/text`。现有 `schema.rs::read_value("usage")` 保留 providers/services 内的窗口字段。时间戳优先；文本支持月份/日期/12小时制/可选 IANA 时区，缺年份沿官方规则选下次日期；无日期且时间已过则加一天。无法解析时保留原描述并按原版去掉末尾括号时区，不自造日期。
- **实现/完成定义**：`usage-model.ts::usageResetLine` 按官方 48小时转天、小时/分钟及到期归零规则格式化，中文省略零单位、英文保留原紧凑时间格式；默认与命名登录都通过 `UsageWindows` 消费。`MainWindow` 传应用语言；无文本时区时使用 NSH `localeSettings().timeZone`，无效时区沿官方降级到系统本地时间。非额度 `text` 读数不显示重置行或进度条；无重置信息不造说明。仅在现有读数/语言/时区响应式更新时重算，不把本节点称为实时 usage event 或持续倒计时。
- **验证/边界**：新增3项既有 Domain 回归用例源码（时间戳与时长边界、时区/跨日/跨年、文本回退），执行0；fixture 补语言 prop。只做官方与冻结 contract/NSH 0.8 文档静态核对及 `git diff --check`；测试/build/check/fmt/Host/Remote/UI 均未运行。Intl 的目标平台行为、真实读数与视觉仍未验收，不解除任何门禁。
- **记忆恢复**：本轮已通过实际记忆目录找到并读取 `codync/feedback/advisor-modeling.md`；此前 `reference/advisor-modeling.md` 是错误路径。其规则是 Select 值可逆地区分 null 默认登录和任意字符串 profile（含 default/null），不因本节点改动或忽略该约束。

### U8e — Usage 配置拖动排序

- **状态/范围**：静态接线待验收；仅补官方 UsageChooser 的指针拖动排序，保留现有键盘方向键及上下移按钮、`setUsageOrder` mutation/Unknown 门控，不改原生协议或 Remote。
- **框架依据**：应用和扩展锁定 NSH `=0.8.0`；源码 checkout `.nsh/official-nsh-0.8.0` 为 `v0.8.0`。官方 `website/docs/touch-and-gestures.md` 与生成 `nsh-client/.nsh/types/nsh/types.d.ts` 提供 responder `dx/dy`、事件 `pageY`、release/terminate、`ViewRef.measure()` surface 坐标与 bounds，以及桌面 mouse 到 Touch responder 的映射。Escape 使用 `keymap.bind`；焦点 View 的 `onBlur` 取消。
- **原版依据/实现**：Electron `renderer/lib/pointer-drag.ts` 启动阈值为4点；`settings/UsageChooser.tsx` 按被指向行的中点 `pastMiddle` 移动。TSX 在 `hypot(dx,dy) >= 4` 后接管，仅在目标行测量范围内按中点重排；移动期间用本地顺序预览，松开仅提交一次 `setUsageOrder`，Escape/blur/system terminate 清空预览。手柄无 press action；NSH press 在离开目标后原生取消，无 DOM click 需另行伪造。
- **静态检查/门槛**：只允许源码/类型静态审查与 `git diff --check`；不运行测试/build/check/fmt/Host/Remote/UI。实际指针捕获、回执与视觉均未验收，不表示 Usage 产品完成。

### U8f — Network connector 选择

- **状态/范围**：静态接线待验收；实现提交 `308445673e58cc386848c0554f2c7a4afe9a87fd` 与 `6cd1bfc76f4f53550317af56ef9fa49f393e41e9` 已推送。按官方创建/加入网络表单补齐 connector 类型选择、Enter 提交与邀请重新生成，不扩 Remote、原生协议或多电脑管理。
- **官方依据与实现**：`official-electron/apps/desktop/src/renderer/lib/network-copy.ts::connectorChoices/connectorFor` 定义 `public`、`private`、`relay` 三种精确值；relay 仅要求非空地址并将 trim 后的地址作为 connector。`NetworkSheets.tsx` 展示方式选择，选择 relay 时展示地址字段。TSX `NetworkPage.tsx` 现使用 NSH `Select` 呈现三选项，relay 地址非空前禁用提交，其它两项原样提交既有 `networkCreate/networkJoin` mutation。
- **契约/边界**：冻结 feature contract 已允许 networkCreate/networkJoin 的 connector 字符串、networkInvite 精确 network ID 和一次性 invite/expiresAt 结果；不增加 API、不根据地址猜网络状态。官方源码没有 URL 语法校验，故不增加未证实规则。刷新前清除旧 invite，关闭或卸载使迟到结果失效；Unknown 不自动重放。
- **验证/门槛**：只对照官方行为、现有 mutation 白名单及 NSH `Select`、`Field.onSubmit` 实现，执行 `git diff --check`；测试/build/check/fmt/Host/Remote/UI 未运行。实际创建/加入/邀请操作、回执及视觉均未验收。

### U2c — 自定义 Agent 创建/编辑入口

- **状态/范围**：静态接线待验收；基线 `2399ca720e236fd18d914c374800cea3bc7c8f05`。Bot 编辑器过去只从 hello.backends 生成 Agent 选项，即使已有 custom 分支和 command 提交字段，新建时也无法主动选择自定义命令；命令输入还被藏在高级配置中。
- **原版依据**：`official-electron/apps/desktop/src/renderer/views/bots/BotEditorView.tsx` 在 loginSeats 后固定添加 `backend:'custom'`，选中后直接呈现 ACP 命令输入；空输入写 null。`drafts.ts::normalized` 只在非 custom 时清空发送的 command。
- **实现与依赖**：`logins.ts::botAgentChoices` 保留 Host Agent 顺序与未知当前值，末尾固定一个自定义命令选项；`BotEditor.tsx` 选中后直接显示输入。切换沿既有 withBotLogin 清除旧 Agent 登录/模型，保留命令草稿；提交继续沿现有 createBot/updateBot、身份检查及 Unknown 门控，非 custom 仍发送 command:null。冻结 feature-contract 和 schema BOT_FIELDS/config_field 已允许 backend/command，无新增协议或原生层修改。
- **验证/剩余**：核 NSH 0.8 Select value/onChange 文档、现有 Field 和官方源码；新增2项模型测试源码（固定 custom 选项/去重/缺省/保留当前值，切换 custom 的草稿语义），执行0。只做静态审查及 git diff --check；创建/保存、实际 Agent 命令执行和 UI 均未验收。测试/build/check/fmt/Host/Remote/UI 禁令不变，本阶段不运行任何命令型 Agent。

### U2d — Bot 权限与 Agent 模式统一选择

- **状态/范围**：静态接线待验收；基线 `3371ceecbe475011abdd7fac18e717c7bc2e0364`。原 TSX 的固定询问/自动批准选项与自由输入 mode 相互独立，无法按 Agent 目录选择、说明真实模式，且切换权限不清除旧 mode。本阶段替换为官方统一选项，仍只编辑草稿，保存时走原 createBot/updateBot。
- **官方依据**：`official-electron/apps/desktop/src/shared/approvals.ts::approvals/withApproval` 与 `renderer/views/bots/ApprovalRow.tsx`。有 modes 时保留 Host 顺序、名称和 description；目录尚无 modes 时提供 Auto/询问我，明确空数组则只提供询问我；自动批准始终另列。未列出的非 Auto 模式按原 ID 显示，不能伪称更保守的询问模式；无 mode 的草稿仍显示询问我。
- **契约/实现**：已核冻结 `agentModels` read 在 `schema.rs::read_value` 保留 modes，Bot 字段白名单允许 permission=ask/auto 与 mode=string/null。新增 `features/bots/approvals.ts` 归一选项；`BotEditor` 移除手输 mode，显示 Agent 原说明及权限说明。选 Agent 模式时写 permission:ask+原 mode；选询问/自动批准时明确写 mode:null；两个字段一次更新并使模板预览失效。目录读取或刷新本身不改草稿、不写 Host，不自动提升权限；沿用当前 backend/login 的 createRead 身份隔离及保存/Unknown 门控。
- **验证与门槛**：对照官方实现和其回归源码，阅读 NSH 0.8 Select 的受控 value/onChange 文档；新增3项模型测试源码覆盖目录顺序与说明、Agent Auto/自动批准区别、显式清空 mode、未知 mode 保留、缺省/空目录差异和只读派生，执行0。静态审查与 git diff --check；测试/build/check/fmt/Host/Remote/UI未运行。真实目录加载/切 Agent、保存与 Host 执行权限仍须合法验收，本阶段不接真实凭据或调用 Agent。

### U2e — Bot 设置中查看已安装 Skill 指令

- **状态/范围**：静态接线待验收；基线 `1e69dac430b9f90acb739a128c3bed9b510a9b5d`。Bot 编辑器原来仅提供 Skill 开关，不能查看其具体指令；本阶段为已安装 Skill 增加只读详情入口，不改安装、启用或保存语义。
- **官方依据**：`renderer/views/bots/BotEditorView.tsx::PluginToggles/onInfo` 打开 `renderer/views/marketplace/SkillSheet.tsx`，按已安装 Skill 的 id 读取正文，显示 name/description、Instructions、空正文和错误。已安装 Skill 不提供 Add 操作；查看说明不等于启用 Skill。
- **契约/接线**：冻结 `skillDetails` read 接受且只接受 id/source 二选一；本入口仅使用 `skills.items[].id`，不传路径或 source。`features/schema.rs` 已提供 name/description 和 markdown。复用 `createRead` 的请求代次、离线清空及卸载保护，关闭详情时清空读取目标；错误单独显示并可显式重读，空字符串显示“没有指令”。正文使用既有 Markdown 组件与 HTTP(S) 链接门控，查看操作不调用 mutation、不修改 Bot 草稿。
- **验证/门槛**：已静态核官方调用链、冻结字段、NSH 0.8 Dialog 文档及既有 Markdown/createRead；只运行 Git diff-check，不新增或运行测试，不运行 build/check/fmt/Host/Remote/UI。真实 Host 内容、弹层焦点/关闭、迟到响应与 Markdown 外观仍待合法运行验收，源码接线不构成产品验收。

### U2f — Bot 网络可见性设置

- **状态/范围**：静态接线待验收；基线 `d1b53f72a99bec06c6f1ffd5aa89afd82285c022`。补齐官方 Bot 编辑器的网络可见性与云端助手联系两个开关，不扩 Network 管理或启用 Remote。
- **官方依据**：`renderer/views/bots/NetworkSwitches.tsx` 要求 Bot draft 字段受支持且 `network.joined` / `network.assistants` 为真，分别编辑 `offeredToNetwork` / `reachableByAssistants`；`shared/models.ts::draftOf` 将不支持的 null 转 undefined。TSX 原始投影以严格 boolean 区分支持与 null/缺省，不用 `assistantsAvailable` 代替 `assistants`，不根据网络条数推断 joined。
- **现有契约与接线**：`networkView({})` 已冻结为全局读取（上游可能异步刷新 peer directory，但不创建/加入/离开网络），保留 joined/assistants；两个 Bot 字段已在 config 投影及 createBot/updateBot 白名单。只在非群聊且草稿含受支持字段时读取；显示条件来自返回字段，刷新/读取失败及 mutation blocked 时禁用开关。操作仅改草稿并使模板预览失效，保存仍沿既有身份核对与 terminal/Unknown 门控。缺省字段不补值、不自动打开权限。
- **验证/剩余**：已静态核官方 NetworkSwitches、NetworkView 类型、字段归一和 schema，核 NSH 0.8 Switch 文档；只执行 Git diff-check，不新增或运行测试，build/check/fmt/Host/Remote/UI 均不运行。当前使用读取快照和显式刷新，未声称原版 network event 实时更新已接通；真实保存、外部可见性与 UI 待合法验收。未修改原生层、Remote 材料或18条保留路径。

### U2g — Bot 模型专属参数与切换语义

- **状态/范围**：静态实现待验收；基线 `a57c8dbf8ef3bab739e773e547a518de27e36874`。原编辑器从目录顶层 options 生成参数，未读取所选 models[].options，切模型只改 model、残留旧参数。本阶段修复实际模型配置链路，不重做登录/权限或线程模型编辑器。
- **官方依据**：`renderer/views/bots/agent-models.ts::modelChoices` 识别名称以 Default 开头的默认模型、用 currentModelId 补默认名称、保留未知当前 ID，并仅消费所选模型的 options；`ModelPicker.tsx::choose/pick/pickEffort` 换模型清空 options、同一选择不改草稿，普通参数取保存值/default/首值，effort 取有效保存值/default/中间档，选择 Agent 默认 effort 时删除该覆盖项。
- **接线**：新增 `features/bots/models.ts` 派生模型和参数选项；Select 使用带前缀的 UI value，防止真实 model ID `default` 与默认选择碰撞。模型与参数一次写入草稿，并使模板预览失效；只读派生不写默认值。冻结 agentModels 的 models 整体投影保留嵌套 options，model/modelOptions 已允许保存，无原生改动。
- **边界**：当前 sanitizer 不投影 defaultModelOptions，按官方缺省语义默认模型不显示参数，不能从 currentModelId 推断支持。模型默认参数能力/fastMode 目录标记、models event、强制 refresh:true 仍需原生层准确合同；本阶段未增加这些能力。effort 用现有 Select 表达离散档位，未宣称官方滑轨、搜索/快捷键或自定义模型输入已完整迁移。
- **验证**：静态核官方 helper/ModelPicker、schema 及 NSH 0.8 Select 文档；新增3项模型回归测试源码覆盖默认/未知 ID、切换清参、模型参数归属和 effort 默认移除，执行0。仅 Git diff-check；测试/build/check/fmt/Host/Remote/UI 均未运行，真实目录、参数保存与 Agent 行为仍未验收。

### U2h — Bot 降级 Agent 链基础编辑

- **状态/范围**：静态实现待验收；基线 `3b780340e1ad3d3102a6726e50ea17dd4b16d3a3`。原 TSX 仅有高级 JSON 文本，本阶段提供可见的链顺序、添加、上移/下移与移除；保留高级 JSON，未声称完整行内模型/Agent 选择器迁移完成。
- **官方依据**：`renderer/views/bots/Fallbacks.tsx::FallbacksRow` 与 `shared/fallbacks.ts::freeLogins/stepAgents/stepOn/moveFallback`：主 Agent 登录身份也占链位置，默认登录加已登录 profile 可选；优先添加首个 available Agent 的首个空闲登录，否则首个可选；最多3个。新项 model:null/modelOptions:{}，移动/移除保留其他项所有字段；当前已退出登录的项保留身份。`BotEditorView` 仅对已保存且 selfFallbacks 能力非 null 的 Bot 显示；TSX 以当前同 ID config 的 boolean（含 false）门控。
- **契约/边界**：hello 已保留 backends 的 available/loginProfiles，config 已保留 selfFallbacks/fallbacks，createBot/updateBot 白名单允许 backend/loginProfile/command/model/modelOptions。所有操作只改草稿并使模板预览失效，不触发 Agent、登录、网络或即时切换；保存仍用既有身份和 Unknown 门控。未增加运行中/休息状态或 switchBack，不猜缺失 agentStep/resting；行内模型选择、切 Agent 临时缓存及 selfFallbacks 自动管理开关仍是单独未完成项。
- **验证**：已读 usage-fields memory，未更改用量读数语义；静态核官方 helper、schema、既有 NSH Each/Button 用法，新增3项测试源码覆盖首选/去重/已登出身份保留、三项限制与排序/移除保真，执行0。仅 Git diff-check；测试/build/check/fmt/Host/Remote/UI 不运行，真实降级触发、保存和 UI 未验收。Remote 禁用、原生层旧树与18条保留路径不变。

### U2i — 降级链行内身份/模型、原 Agent 缓存与自动管理

- **状态/范围**：静态实现待验收；基线 `b3aebf8c9c7abdb4789033d7e09fcb9ee0211e69`。承接 U2h，补齐每行 Agent/登录选择、所选模型及参数编辑、切 Agent 的原项临时缓存、可信 selfFallbacks 自动管理开关；没有新增原生方法。
- **官方规则**：`Fallbacks.tsx::FallbackRow` 的 own/stepOn/loginSeats：同 Agent 换登录保留该项其他字段；跨 Agent 首次暂存完整原项，新 Agent 默认 model:null/options:{}；再次切别的 Agent 仍保留最初缓存，切回且缓存登录未被占用时恢复原项并清缓存。最后使用用户点选的 loginProfile；已退出登录的当前/缓存身份仍可显示，但缓存身份被主 Agent/别的项占用时不得恢复或新选。每次选择重新检查当前完整草稿的占用关系。
- **接线与保存**：`FallbackEditor.tsx` 每行独立读取 agentModels，以 backend/login 的稳定 computed key 跟踪，custom 不请求目录；复用 U2g 模型/参数语义，显示读取中和错误，重读不传受限 refresh:true。原配置和命令随原项缓存保留，缓存不写 Host。按位置+顺序代次维持行，添加末项/编辑本行不销毁已有缓存，移动/移除/高级 JSON 替换/切主 Agent 后重建；外部替换本行清缓存。写入前核原行引用，所有变动使模板预览失效，仍走已有 updateBot 保存及 Unknown 门控。
- **自动管理门控**：已核 schema BOT_FIELDS/public_config 的 selfFallbacks 严格 boolean 投影及 config_field 的 boolean 写入。只在当前同 ID 已保存 Bot 支持时显示，false 也代表支持；开关编辑 draft.selfFallbacks，语义为允许 Bot 自行调整该链，不代表当前已发生调整。缺省/null 不推断能力。
- **验证/剩余**：新增2项测试源码覆盖含自定义命令的跨 Agent 往返、同 Agent 换登录保参、缓存登录被占用时拒绝与采用空闲登录不恢复旧参数，执行0；原3项仍未执行。已静态对照官方代码、NSH Each/computed 文档及冻结 schema，只运行 Git diff-check；测试/build/check/fmt/Host/Remote/UI 未运行。任意模型 ID 仍可通过保留的高级 JSON 编辑，未宣称官方 picker 搜索/快捷键/滑轨完整；运行中/休息投影与 switchBack 未接入，真实保存/降级/回退以及 UI 生命周期待合法验收。

### U2j — Advisor mode 基础配置

- **状态/范围**：静态接线待验收；基线 `e71a1d183c885b9119e62b24dd8a1028bb526046`。补 Bot 设置中的 Advisor 启停、启用时的线程 Agent 默认和专属模型参数；不重复普通 fallback editor，也不接运行中状态/switchBack。
- **官方依据**：`shared/fallbacks.ts::withAdvisor` 关闭会清 `threadAgent:null/threadFallbacks:[]`；开启普通 Agent 时复制本体 backend/login/model/options 与 fallback 链；主 Agent 是 custom 时选首个 available backend（否则首个目录项），采用默认登录和空模型/参数、线程 fallback 空链。`BotEditorView` 只在已保存 Bot 的 `threadFallbacks !== null` 时提供 Advisor 控件。
- **契约与接线**：当前同 ID config 必须 `threadFallbacks` 是数组才显示（空数组也是可信支持），并沿既有 `updateBot` 字段白名单保存 `threadAgent/threadFallbacks`。线程模型读取沿 `agentModels({backend,loginProfile})`，复用 U2g 的已投影 models[].options；改线程 Agent 时清模型/参数，模型选项变更只改 threadAgent。没有额外 command/Session/native 接口。
- **范围限制**：本阶段线程 Agent rail 只允许选 Agent 默认登录；线程链编辑后续由 U2k 承接，线程主 Agent 登录选择与去重由 U2l 承接。不显示/推断 `threadAgent` 运行状态、agentStep/resting 或 switchBack。不能把本节点当完整 Advisor parity。
- **验证**：新增3项模型测试源码覆盖普通 Agent 初始化/关闭清空/custom 默认 backend/线程模型替换，执行0。静态核官方 helper/路由门控、schema 白名单和 agentModels 投影；仅 Git diff-check，不运行测试/build/check/fmt/Host/Remote/UI。真实保存、线程运行及 UI 未验收。

### U2k — Advisor 线程降级链编辑

- **状态/范围**：静态接线待验收；基于 U2j 已有 `threadAgent/threadFallbacks` 投影与 `updateBot` 白名单，仅复用普通 fallback 链的身份选择、最多三项、模型/参数编辑、排序/移除及逐行临时缓存语义；不增加 native 方法。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/bots/BotEditorView.tsx` 将 Advisor `FallbacksRow` 作为 `threads` 模式展示；`Fallbacks.tsx` 以 `threadAgent` 为首个占用身份、对 `threadFallbacks` 复用同一 `stepAgents/stepOn/moveFallback/FallbackRow` 逻辑。threads 链选择必须排除 threadAgent 与其它行的相同 backend/login，支持已登录 profile 和当前已退出身份保留；同 Agent 换登录保留模型/参数，跨 Agent 按 U2i 规则临时缓存原完整行。
- **接线**：`FallbackEditor` 接受独立 `threadFallbacks` 字段并将 threadAgent 映射为链头；`BotEditor` 为 Advisor 链使用独立位置/顺序 key、编辑回调和缓存生命周期。添加只追加不重建既有行；移动/移除、Advisor 开关或切换线程主 Agent 时重建行缓存；所有更改只写对应草稿字段并失效模板预览，最终仍经既有 `updateBot` 与 Unknown 门控保存。
- **边界/验证**：不接 `agentStep/resting`、运行状态、`switchBack` 或多登录事件；`threadFallbacks` 缺失仍不推断 Advisor 能力。新增测试源码未添加，既有测试/build/check/fmt/Host/Remote/UI 熔断不运行；本阶段仅静态审查与 `git diff --check`，真实保存、身份选择、缓存生命周期和 UI 未验收。
- **续审纠正**：`8448711` 的添加按钮漏传 `addBotFallback` 必需的 hello 参数；U2l 静态续审发现并补入 `object(hello.value())`，沿既有 available/loginProfiles 规则选空闲身份。U2k 的静态审查没有证明这一调用可运行，修正后仍待合法类型/运行验收。

### U2l — Advisor 线程主 Agent 登录选择与链身份去重

- **状态/范围**：静态接线待验收；parent `84487110aab05eaaa3fa6364b5f8b6bf64e00ab7`。承接 U2j/U2k，增加线程主 Agent 登录选择，修正切主 Agent 未移除重复线程 fallback 的行为，补齐 U2k 添加按钮目录参数；仅 TSX、测试源码与本计划变更。
- **官方依据**：`renderer/views/bots/ThreadsAgentRow.tsx` 的 `loginSeats` 调用 `shared/fallbacks.ts::withThreadBackend`：同 backend 换登录保留完整线程 Agent 项，跨 backend 用空 model/modelOptions；从 threadFallbacks 移除与新 backend/login 完全相同的项，其余项原样保留，同一选择不变。`seats.ts::loginSeats` 提供默认登录、已登录 profile 与当前 profile，不启动认证，也不以聊天主 Agent 身份限制线程主 Agent。
- **现有合同与接线**：hello 的 backends.loginProfiles、config.threadAgent/threadFallbacks 及 `updateBot` fallback 字段验证已经支持 backend/loginProfile/model/modelOptions。新增 `withAdvisorLogin` 与 `advisorLoginChoices`，界面沿既有 agentModels 读取目录；默认 null 与实际名为 default/null 的 profile 用不同 UI value。选择写入前复核 mutation 门控与当前同 ID Advisor 支持；只更新线程 Agent/链、重建线程行缓存、失效模板预览，不修改普通 fallbacks 或主 Agent 参数。
- **验证/剩余**：新增2项测试源码覆盖同 Agent 保参、跨 Agent 清参、精确去重、无变更/禁用保护、已登出当前身份及默认登录值区分；执行0。本阶段只做官方/冻结 schema/NSH Select 文档的静态核对与 `git diff --check`；测试/build/check/fmt/Host/Remote/UI 均未运行。真实保存、目录变化与 UI 生命周期未验收；不新增多登录事件、运行状态或 switchBack，相关 native 精确契约仍缺失。

### U2m — 长聊天摘要时机基础设置

- **状态/范围**：部分静态接线待验收；parent `7de39a84d7183eed221ff81ca917120d0be2cd0d`。补入原编辑器尚无入口的 `compaction` 基础设置，只提供当前桥支持的 `off`（自动，交给 Agent）和 `early`（Codync 提前摘要）。已有数值阈值仅按原版 K 单位展示并保持，不自动改成预设。
- **官方依据**：`renderer/views/bots/BotEditorView.tsx:193` 仅在 saved.compaction 非 null 时显示 `CompactionRow`；`CompactionRow.tsx` 选择值为 draft.compaction ?? bot.compaction，说明自动由 Agent 在上下文满时处理，其余策略由 Codync 更早处理。`renderer/lib/compaction-options.ts` 定义 off/early/nearLimit 和需要 compactionTokens 的自定义大小；本阶段不移植无合同支持的分支。
- **现有合同/门控**：`nshm/src/bridge/features/schema.rs::config_field` 的 compaction 当前只接受 null、off、early 或正整数；`public_config` 按同一验证筛选字段，BOT_FIELDS 与 updateBot 已允许提交。TSX 要求已保存同 ID Bot 的当前投影为 off/early/正安全整数；缺省/null/非法值不由 draft 默认值推断能力。UI 回调再次复核身份支持和 mutation 门控，只允许 off/early，变更沿既有草稿/模板失效/updateBot 保存；未操作时保留原数值。
- **后续状态**：U5.1 接入后，当前 native 已只读投影 `nearLimit` 和有界 `compactionTokens`；TSX 已显示 nearLimit 只读状态、Host 预设及受窗口约束的自定义 token 大小，并沿已允许的正整数 `compaction` 写入。nearLimit 的写入仍被 `config_field` 拒绝，因此不可选择/提交；本节点运行与摘要行为仍待合法验收，不扩写 `BOT_FIELDS`。
- **验证**：新增2项测试源码覆盖可信能力门控/缺失与无效值、已有阈值保留及禁用选项；执行0。只做源码/schema/NSH Select 文档静态核对与 `git diff --check`。测试/build/check/fmt/Host/Remote/UI 门禁不变，真实保存、Agent 摘要效果与视觉均未验收。

### U2n — 项目默认顺序与移除

- **状态/范围**：静态接线待验收；parent `0986616ecd6ade0cf04f076d0fab13af1e6006b1`。承接 U2 的项目配置范围，补齐项目行的“默认项目”“设为默认”“移除项目”，保留既有手动路径编辑且明确其不是目录选择器。
- **官方依据**：`renderer/views/bots/ProjectsRows.tsx::ProjectsRow` 和 `projects.ts::withDefaultProject/withoutProject`：首项是默认项目，设为默认把准确路径移至首位并保留其余顺序，移除按准确路径过滤，末项移除提交空数组。按 Electron 实现仅修改 projects，不清 sharedFolders、不改 cwd/worktreeMode，不把移除配置当成删除目录。
- **已有合同/门控**：`hello.projects === true` 已在 read 白名单；`projects` 在 BOT_FIELDS/public_config/createBot/updateBot 中是完整字符串数组。读取中/失败不开放新增操作；已保存 Bot 还要求当前同 ID 投影含合法 projects 数组，缺省/null/预算截断不当空数组。操作前复核 capability、身份、pending/Unknown/offline 门控与准确路径仍在草稿，只写草稿并使模板预览失效，沿既有提交/回执保存。
- **边界与验证**：新增2项模型回归源码，执行0；静态核官方行为、冻结 schema 和 NSH 0.8 Each/Button 文档，执行 `git diff --check`。不增 native/OS 接口；FolderPicker、projectGitRepos/worktreeFill 及共享目录专用编辑仍不补造，原有工作目录/高级配置不在本阶段重写。测试/build/check/fmt/Host/Remote/UI 门禁保持，真实保存、线程起始目录与视觉未验收。

### U2o — 主 Agent 自定义模型 ID

- **状态/范围**：静态接线待验收；parent `e7cd9c6`。补齐 U2g 明列的任意模型 ID 输入缺口，限主 Bot 编辑器；不重做目录选择、Advisor 或 fallback 行结构，不宣称所有 ModelPicker 入口完成迁移。
- **官方依据**：`renderer/views/bots/ModelPicker.tsx::custom/choose` 对输入 trim，仅在与现有选项 ID/名称不精确重复时提供自定义项；选择新模型写准确 ID 并清空旧 modelOptions。没有模型目录也允许指定 ID，选择本身不调用 Agent。
- **冻结合同与接线**：BOT_FIELDS/public_config/createBot/updateBot 已支持 model:string/null、modelOptions:string map；config_field 的 model 字符串上限4096 UTF-8字节且不得含 NUL。本阶段 helper 在草稿前执行相同边界校验；默认选择 null 与实际 ID `default` 不混淆，已选未知 ID 保持原参数。按钮/输入提交使用同一 handler，复核 mutation 与保存 Bot 身份，只改草稿/使模板预览失效；切 Agent/登录清空尚未应用的输入。目录后续变化在点击时重新核对，不推断 defaultModelOptions 或发起强制刷新。
- **验证与边界**：新增2项模型测试源码，执行0；静态核官方 ModelPicker、冻结 schema、NSH 0.8 Input/Signals 文档并执行 diff-check。测试/build/check/fmt/Host/Remote/UI 门禁不变；输入被接受不证明 Agent 支持该模型，真实保存及执行未验收。共享目录专用编辑仍缺 projectGitRepos/worktreeFill；本阶段不扩原生投影，不改 Remote/保留路径。

### U2p — Bot 头像色形配置

- **静态续审**：主实现 `0dd3e666ceafbfe7dbfcc3a185fd52ba6801dd6e` 已推送；续审将 Select 值明确归一到 string/null，避免重复 signal getter 无法收窄 Json 类型；只对非群聊显示，回调重新核对当前 Bot 身份和 pending/Unknown/offline 门控，同值不改草稿。无运行验证。
- **状态/范围**：静态接线待验收；parent `9af2530e99b9df28ec0f399aa7c0076ddd1b1f9e`。补 Bot 创建/设置中的头像色形选择，不触及自定义图片上传或系统文件操作。
- **官方依据**：`renderer/views/bots/parts.tsx::AvatarPicker` 以 `theme.ts::AVATAR_COLORS/AVATAR_SHAPES` 提供11个固定颜色及8个形状；`drafts.ts::newDraft` 分别随机选择初始颜色与形状。值沿 avatarColor/avatarShape 保存。
- **已有契约与接线**：字段已在 `BOT_FIELDS/public_config/config_field`、createBot/updateBot 白名单中，合法类型是有界字符串；新建草稿在组件初始化时独立随机选择官方值，编辑使用精确投影值，未知旧值保留且不在用户操作前归一。Select 只写用户选中的白名单值，复用原 mutation/Unknown 与模板失效行为。
- **边界/验证**：新增2项固定列表/随机边界测试源码，执行0；静态核官方色板、NSH 0.8 Select 与现有字段合同，执行 Git diff-check。当前客户端不提供 CharacterAvatar/custom icon 绘制/上传接线，本阶段只恢复可保存色形设置，不宣称 TSX 列表头像渲染或自定义图标完成。测试/build/check/fmt/Host/Remote/UI 均未运行。

### U2q — 降级 Agent 自定义模型 ID

- **状态/范围**：静态接线待验收；parent `d11957c1ca1a353118039a73e1a5694723c7a42e`；实现提交 `7df5aea09a0c6eeff1733690c2203ad54f5fa1a0` 已推送。复用 U2o 的模型 ID helper，为普通 fallback 与 Advisor thread fallback 的行编辑补齐目录外模型 ID 输入，不重复主 Agent 输入、不增加 native seam。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/bots/Fallbacks.tsx::FallbackRow` 使用与主 Agent相同的 `ModelPicker`；`ModelPicker.tsx::custom/choose` 对任何该组件实例提供 trim、精确重复过滤及选择后清空 model options 的行为。
- **现有契约/实现**：`FallbackEditor` 已按每行身份读取 `agentModels`，fallback 写入仍由 `BotEditor` 按原行引用与当前位置复核；`schema.rs::fallback` 接受行内 model 字符串及 modelOptions map。TSX 复用 `customBotModelId/withCustomBotModel` 的 UTF-8 4096 字节、NUL、目录重复校验，按钮/Enter 共用写入，选择后清空参数；输入只作为本行临时草稿，不触发 Host 请求或 Agent 执行，最终沿现有 Bot 保存与 Unknown 门控。
- **身份/草稿边界**：按钮和 Enter 都检查原 Bot ID 与当前 config、pending/Unknown/offline 门控；选择 Agent/登录或外部替换该行时清空未应用输入。已有完整行缓存仍独立保留，模型修改只替换 model/modelOptions，不丢 command/loginProfile；不把输入保留到另一身份或写入 Host。
- **验证/风险**：只做官方源码、现有 helper/schema、NSH 0.8 Input/Signals 文档和静态代码审查及 `git diff --check`；不运行测试/build/check/fmt/Host/Remote/UI。已有 helper 的 U2o 回归源码仍未执行；本节点不新增重复 helper 测试。真实目录/保存/Agent 支持与行组件生命周期未验收。

### U2r — Advisor 线程主 Agent 自定义模型 ID

- **状态/范围**：静态接线待验收；补齐 U2j/U2l Advisor 线程主 Agent（`threadAgent`）目录外模型 ID 输入，不修改普通主 Agent、fallback 行、线程登录或运行态。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/bots/ThreadsAgentRow.tsx` 使用共享 `ModelPicker`，其 `ModelPicker.tsx::custom/choose` 同样提供目录外 ID、trim/去重及切换模型清空 modelOptions；线程 Agent 的 backend/loginProfile 与 model/options 分开处理。
- **现有合同与实现**：`threadAgent` 经 `schema.rs::fallback` 验证，允许 `model` 字符串及 `modelOptions` 字符串映射；Advisor 目录沿当前 `{backend,loginProfile}` 的 `agentModels` read。TSX 复用 U2o `customBotModelId/withCustomBotModel` 的4096 UTF-8字节、NUL、精确重复校验及新模型清空旧参数。独立临时输入在切换线程 backend/loginProfile、已列模型选择或线程身份变化时清空；应用时核对当前同 Bot Advisor 能力及 mutation 门控，只改 threadAgent 草稿并失效模板预览。
- **边界/验证**：不推断 `defaultModelOptions`，既有 botModels 只消费实际投影目录提供的 options；不调用 Agent 或新增协议。只做官方/冻结 schema/NSH Input/Signals 静态对照与 `git diff --check`；不运行测试/build/check/fmt/Host/Remote/UI。真实目录、保存、Agent 支持与 UI/焦点行为仍未验收。

### U2s — 主 Agent 登录档案与默认身份区分

- **状态/范围**：静态修复待验收；parent `3eebd46100643a2ad73232e94034912eb19d53ba`。主 Agent 登录 Select 以前用 `default` 代表 null，又直接用真实 profile ID 作为 value；合法 ID `default` 因而与默认项冲突，选择该档案会写入 null。只修复此主 Agent 选择链路，不重复 U2q/r 或改变 Advisor/fallback 的选择规则。
- **官方依据/合同**：`renderer/views/bots/seats.ts::loginSeats` 的默认身份为 null，命名档案保留原 ID；`shared/fallbacks.ts::withBackend` 同 backend 换登录保留模型/参数，只移除准确身份重复的 fallback。现有 `hello.backends[].loginProfiles` 与 Bot `loginProfile:string|null` 投影、`updateBot` 白名单完整支持，不需新接口。
- **实现**：`botLoginChoices` 使用 JSON 编码的 UI value 区分 null、字符串 default/null 及其它 ID，同时携带准确 `loginProfile`。界面选择在最新目录中查找条目，复核原 Bot 与 mutation 门控后传原 profile 值，不将 UI 编码写入草稿/Host。目录缺失仍保留当前档案；沿原 `chooseLogin/withBotLogin` 清未应用模型输入、保留同 Agent 参数、按准确登录去重降级链及失效模板预览，不发起登录或凭据操作。
- **验证/边界**：静态核官方行为、schema、NSH 0.8 Select 文档及唯一产品调用点，执行 `git diff --check`。更新原登录模型用例并新增1项身份碰撞/往返/准确去重回归源码，执行0；未运行测试/build/check/fmt/Host/Remote/UI。真实保存、档案认证及 UI 仍未验收。

### U2t — Bot 团队管理能力按 roster 门控

- **状态/范围**：静态接线待验收；修复已存在 Bot 草稿缺少 `manageTeam` 时无法编辑的问题；不新增 Bot 管理操作、协议或能力推断。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/bots/BotEditorView.tsx` 以 roster 中任意 `manageTeam !== null` 判断 Host 是否支持，再对当前 Bot 使用 `draft.manageTeam ?? false`；`shared/models.ts::botOf` 将缺失字段归一为 null。既有 `public_config` 只保留真实 boolean，且 `config_field`/`BOT_FIELDS` 的 `manageTeam` 写入已允许 boolean。
- **实现**：TSX 仅当任一 roster Bot 显示显式 boolean（true 或 false）时提供当前 Bot 开关；当前字段缺失按官方 false 初值显示，但不在打开页面时写入。用户操作再次核 roster 能力、mutation 门控和当前 Bot ID，再将 boolean 写入草稿，保存继续走既有 `updateBot`。
- **验证/边界**：新增1项 capability helper 测试源码覆盖空/缺失/null 不支持、true/false 支持，执行0。只静态核官方投影和 schema，并执行 `git diff --check`；不运行测试/build/check/fmt/Host/Remote/UI。缺失当前 Bot 字段只作为 UI 初值，不把它宣称成已保存 false。

### 节点状态

| 子节点 | 状态与实际产出 | 证据 / 下一动作 |
| --- | --- | --- |
| 计划追踪基线 | 已提交并推送 `aa07388`；仅计划文件 | 基于 `95b99b7`，未带入 Remote 审计目录 |
| U0a 当前集成摘要 | 静态修订完成；原失败日志和历史验收保留 | `nsh-tsx-status.md` 当前表；核 `reads.rs` main/thread 分派、Store scope、Conversation page 消费、lead 投影和 queue action 分派；不产生运行通过结论 |
| U0b 全文件/路由映射 | 进行中，未宣称 inventory 已验收 | 已完成 Threads、Memory、Network/Usage、Routine Follow-up、Computers、Settings General、Library 入口的增量 crosswalk；全量 renderer 文件和路由交叉核验仍未完成，保留原 inventory checkbox |
| U0b Memory 源码职责映射 | 本轮窄范围静态映射完成，全量节点仍进行中 | 见本节五项原文件对应关系；确认官方文件内容为只读，设置写入不等于笔记编辑；无代码扩展、测试或视觉结论 |
| U0b Network/Usage 源码映射 | 本轮静态对照完成，全量节点仍进行中 | Network 高级管理依赖原生精确动作和多 Session roster；Usage 读写接线与原版交互差异见执行记录；无实现/测试 |
| U0b Computers 路由源码映射 | 本轮静态对照完成，全量节点仍进行中 | 本机 Host 状态与 connect/refresh 已接线；SSH/账户/Cloud/配对/其他账户电脑依赖未启用的 Remote session 和可信 native 投影/回执；无安全独立差异，本轮无代码实现或运行验收 |
| U0b Settings 主路由映射 | 静态对照完成；两处平台标签已修复，待验收 | 官方 `window.codync.platform === 'darwin'` 与生成声明 `process.platform === 'macos'` 已按各自平台枚举映射；本轮改 Computers 标题和 Settings 分组文案。其余 General 缺项按消费链/Remote/native 依赖记录，未造空控件；测试/build/UI 未运行 |
| U0b 五组路由源码 crosswalk | **完成（仅映射节点）** | 官方/TSX/桥三方静态映射已形成；未把映射本身计作产品功能验收。保留下列实现与依赖状态 |
| U0b Extensions Agent filtering | **官方资格静态接线待验收** | U5 投影现提供显式 `curated`；TSX 使用 `available || installed === true || curated === true`，缺失字段不满足 curated-only 资格。真实 catalog/UI 未验收 |
| U0b Settings Support links | **静态接线待验收** | 三个官方固定 HTTPS 链接用 NSH `openUrl` 打开，并把 `{opened}`/异常呈现给用户；不需 Host/native 接口。测试、真实外部打开和 UI 均未运行 |
| U0b Workflows / ChatWindow / Settings / Routine editor parity | **接线待验收 + 子能力依赖阻断** | Workflows 已有的 graph/run 接线不覆盖 side chat/持续状态；ChatWindow desktop commands、Settings access/voice/自动更新、Routine OS FolderPicker 缺精确 NSH capability/接入。逐项见本轮矩阵 |
| U6c Routine 保存快捷键 | **静态接线待验收** | `mod+s` 调用现有 guarded save；官方与 NSH keymap 声明对照完成；测试/UI/跨平台焦点未运行 |
| U6d Routine 初载恢复 | **静态接线待验收** | 初载重读与草稿校验分离；按钮/快捷键同一保存门控；新增1项回归源码执行0，无 native 修改 |
| U6e Routine 列表持续更新 | **实现与接口静态对齐；运行待验收** | 按原版读取完成后间隔3秒刷新，页面/目标/在线生命周期清理；新增1项回归源码执行0，无 native 修改 |
| U6f Routine 原排程保留 | **静态接线待验收** | 官方只允许 keep/cron/webhook；interval/once 保持 Bot 原触发器，不展示伪编辑项；新增1项回归源码执行0，无 native 修改 |
| U6g Routine Follow-up 取消 | 静态修复待验收 | 对齐官方直接取消，不再额外确认；保留现有 `{botId,id}` mutation 与结果门控，删除 Routine 仍需确认；未运行验证 |
| U6h Extensions 已安装汇总 | TSX 实现待验收 | 汇总 `connectors`/`skills` 当前公开只读项，并复用已有登录、Skill 说明与移除 contract；定向页面套件 15/15 通过，包含汇总视图 UI 用例；bundle 构建成功；check 因既有跨模块类型错误失败 |
| U0b Routines 列表状态摘要 | 静态对照完成；U6b 已静态接线 | 已集成 schema 保留 runs，官方摘要优先级/字段已核；纠正此前仅根据文档表格判定 native 缺口。编辑器其余行为待审；未运行验证 |
| U6b Routine 运行摘要 | 已静态接线待验收 | 卡片消费当前 runs；active → 排程错误 → 最近失败/中断 → 排程描述，保留 Host 顺序。没有轮询频率变更、协议扩展或测试/Host/UI 运行 |
| U0b Library 路由映射 | 静态对照完成；Artifact HTML 保存静态接线 | 官方 DetailsPanel pane 对应正式注入的 TSX `LibraryPage` 主路由/产物卡入口；读取/rename/Artifact 保存已接线。Bot FileRow 保存与 Open in browser 仍受各自契约阻断；真实 Host、picker、文件系统及 UI 未验收 |
| U8a Usage label/旧读数状态 | 已静态接线待验收 | 按官方 windowTitle/isOutOfDate 消费 label/failedAt，缺 label 兼容旧别名；新增2项模型用例及既有 UI fixture 修订执行0；无原生修改或真实服务请求 |
| U8b Usage 读数顺序 | 已静态接线待验收 | 按当前 services 顺序排列，未列入项保留首次出现次序；显示成员来自 providers，读数更新不复用旧值；新增3项模型回归源码执行0，既有排序 action/Unknown 门控不改 |
| U8c Usage 配置区无读数提示 | 已静态接线待验收 | 对 shown service 按官方语义检查默认及全部 login profile 的 windows；新增1项模型回归源码执行0，未改原生或 mutation 行为 |
| U6a Routine Follow-up 时间 | 已静态接线待验收 | 对照官方 `followUpLine` 实现到期/同日/跨日显示，使用所选语言和系统时区；新增 formatter 回归源码及隔离 Routine fixture/UI 断言，执行0；无原生改动 |
| U2b 并行线程能力门控 | 本轮实现完成，静态审查后提交 | 官方 BotEditor 仅在 saved.maxThreads 可用时显示；TSX 使用同 ID 的当前 `botConfig()` 字段存在性区分缺省（不支持）与 null（Unlimited），新 Bot/不支持 Host 不显示控件。沿现有 draft/updateBot，无 native 扩展；熔断测试/build/UI 未运行 |
| U2c 自定义 Agent 入口 | 静态接线待验收 | 固定提供 custom 选项并直接显示 ACP command 输入，沿既有创建/保存契约；2项模型用例源码未运行，不代表 Host 能执行该命令 |
| U2d Bot 权限/模式选择 | 静态接线待验收 | 依据已有 agentModels.modes 生成统一选项，保留未知 mode，选择询问/自动批准明确清空 mode；3项模型用例源码未运行，真实权限行为未验收 |
| U2e Bot Skill 指令详情 | 静态接线待验收 | 按已安装 Skill id 读取名称/说明/正文；加载、空正文、离线与错误分离，不修改启用项或草稿；无新原生契约，无运行/视觉验收 |
| U2f Bot 网络可见性 | 静态接线待验收 | 受支持的 Bot boolean 字段与 networkView.joined/assistants 双重门控；只改草稿，保存沿原契约；事件实时更新和真实可见性未验收 |
| U2g Bot 模型专属参数 | 静态实现待验收 | 所选 models[].options、切模型清参、默认/未知模型及 effort 默认语义已接线；3项测试源码未运行；defaultModelOptions 等未投影能力不推断 |
| U2h Bot 降级链基础编辑 | 静态实现待验收 | 已保存且支持的 Bot 可添加空闲登录、排序和移除；保持原模型/命令字段，3项测试源码未运行；行内编辑后续见 U2i，真实降级行为未验收 |
| U2i 降级链行内编辑/缓存 | 静态实现待验收 | 身份/模型/参数、原 Agent 临时缓存及可信 selfFallbacks 开关已接；新增2项测试源码未运行；Host 保存/降级及 UI 生命周期未验收 |
| U2j Advisor mode 基础配置 | 静态接线待验收 | 已有 threadAgent/threadFallbacks 合同支持启停、默认线程 Agent 与模型设置；Advisor 线程 fallback 链编辑由 U2k 承接；运行状态/switchBack 未接；3项测试源码未运行 |
| U2k Advisor 线程降级链编辑 | 静态接线待验收 | 复用冻结字段及 U2i 行编辑规则，链身份以 threadAgent 为头，至多3项；不增加协议；当前阶段未新增/运行测试，保存与 UI 未验收 |
| U2l Advisor 线程登录与链去重 | 静态接线待验收 | 现有 loginProfiles/草稿写入支持线程主 Agent 登录选择；同 Agent 保参、跨 Agent 清参并移除准确重复身份；修正 U2k 添加缺参，新增2项测试源码执行0；运行状态/switchBack 仍阻断 |
| U2m 长聊天摘要时机 | 静态接线待验收；nearLimit 写入仍依赖 schema | U5.1 接入 nearLimit 只读展示、受限预设及自定义窗口；写入仅使用已有 compaction 正整数契约，nearLimit 不可写；2 项测试源码未运行，真实摘要行为未验收 |
| U2n 项目默认顺序与移除 | 静态接线待验收 | hello.projects 与当前 Bot 完整 projects 门控；默认项目置首/准确路径移除及空数组提交，保留其余配置；2项测试源码执行0，目录选择器和真实 Host/UI 不计作已验收 |
| U2o 主 Agent 自定义模型 ID | 静态接线待验收 | 新 ID 清旧参数，精确去重、UTF-8/NUL 边界与原保存门控；2项测试源码执行0，真实模型支持/Host/UI 未验收 |
| U2p Bot 头像色形配置 | 静态接线待验收 | 新建 Bot 按官方色板随机默认，编辑保留未知值并提供固定形状/颜色选择；2项测试源码执行0，客户端头像绘制/自定义图标及真实保存未验收 |
| U2q 降级 Agent 自定义模型 ID | 静态接线待验收 | 普通与 Advisor fallback 行复用 U2o 精确模型 ID 校验、行级草稿及原保存门控；无协议扩展，无新测试源码，运行/Host/UI未验收 |
| U2r Advisor 线程主 Agent 自定义模型 ID | 静态接线待验收 | `threadAgent` 模型输入复用 U2o helper；切换线程身份/已列模型时清空临时输入，保留登录/模型选项语义；无协议扩展，无运行/UI验收 |
| U2s 主 Agent 登录档案与默认身份区分 | 静态修复待验收 | null 与命名 default/null 分离；准确 profile 写入、同 Agent 保参及降级身份去重保持；新增1项回归源码未运行，无原生修改 |
| U2t Bot 团队管理能力按 roster 门控 | 静态接线待验收 | roster 显式 boolean 证明能力后允许当前 Bot 从 false 初值编辑；缺失不自写 Host；1项 helper 回归源码未运行，无原生修改 |
| U1a 启动/选择/恢复源码复核 | 本次只读复核完成；完整运行验收阻塞 | `App.tsx` 建立 Session/Store 而不自动 connect；`store.ts` 保留 fault、selection/readiness、explicit connect/refresh 路径；未发现本轮可据此独立修正的新缺陷。当前生成绑定/build/Host/截图门禁未变，转入 U2 的独立源码遗漏 |
| U4a 分组投影与 TSX 接线 | U4a.3/4 已推送；静态接线待验收 | native `f488f167a5bdacbba05df39e2b8409e8385907cc`；TSX `8ac4ab4ad7d0adbd9ac25f6f285f42fdce24a114`。新增7项 TSX、3项 native 用例源码未运行；U4a.5 name-event/computer.name fallback 仍阻断 |
| U2a Bot 用量保护设置 | 已接线待验收；入口提交 `ecd5c96` 已推送 | `BotEditor.tsx` 对已保存且当前投影 `slowNearLimit` 为 boolean 的 Bot 显示原版开关与说明；静态续审将能力门控绑定 `client.botConfig()` 的当前相同 ID，不使用打开编辑器时的旧快照。复用 draft 与既有 `updateBot` 提交，未新增 native 协议。类型/构建/Host/UI/截图和既有测试均未运行；真实保存行为待合法验收 |
| U4a.1 官方语义/TSX 兼容矩阵 | 静态审查完成；仅计划更新 | 基于当前 HEAD `e16314296b0963203a33c55162493a4f0cae0a82`、official `shared/work.ts` 与 `ThreadsPage.tsx`、owner `CONTRACT-REVIEW` 输入；见 U4a 字段矩阵。未改 TSX/native 实现，未运行验证 |
| U4a.2 native 分组/排序投影 | 已冻结 `61c5426`，三个新增测试执行 0 | parent 固定 `3fb761ae9193e84c7655ababad3c3cfed531a4d0`；三路径 SHA 实核一致，独立审入 `f488f16`；旧树 18 个脏路径未改动 |
| U8e Usage 配置拖动排序 | 静态接线待验收；HEAD `40ca293bfa1ec3dfeb59f77acd698e6ec06166bd` | 使用仓库锁定 NSH 0.8.0 responder/坐标测量 API，4 点移动阈值、行中点目标、局部预览、release 单次提交及 Escape/blur/terminate 取消；沿用 `setUsageOrder`。未运行测试/build/check/fmt/Host/Remote/UI；真实指针、回执与视觉未验收 |

U8d 已补齐重置时间/文本回退的静态接线（见执行记录）；新增3项用例源码未运行，真实 Intl/Host/UI 仍待合法验收。

## 当前下一步顺序

1. U0a 已收束当前状态冲突；U0b 仍按官方 renderer 文件与现有路由逐步交叉核验，已完成的 Threads/Memory/Network/Usage/Routine Follow-up/Computers 映射不得重复；全量 inventory 未审部分保留原状态。U2a 源码入口已接线，需在合法验证条件改变后验收。
2. U4a.3 审入已推送，U4a.4 静态接线交付；U4a.5 等精确 Session 元数据契约，当前不扩 native；不声称 name-event、真实分组/排序或完整 parity 已验收。
3. U8a Usage 显示差异、U6a Routine Follow-up 时间文案、U6b 列表运行摘要与 U6c Routine `mod+s` 已静态接线；U5.1 已接 curated projection。U0b 五组源码 crosswalk 完成，Settings Support HTTPS 链接现已静态接线；U6h 补齐 Extensions 已安装汇总。继续从其余未审 renderer 或有合同支持的实质差异中推进；desktop commands、updater 自动偏好、OS FolderPicker 与跨电脑扩展仍须精确 capability/授权后再决定。运行验收仍需按目标评估门禁。
4. 仅在协调者提供新且非等价的验收条件后，逐阶段重评 U1…U11 的运行验证；不是本计划的默认立即动作。
5. U6d 已修复有源码证据的初载失败恢复阻断，U6c 保存门控同时收敛；不重复该节点或扩写路由映射。U6 文件夹选择、U4a.5 实时电脑名与 Remote 仍各守现有依赖边界；下一独立产品阶段须有现成契约和实际差异依据。
6. U6e 补入既有契约可支持的 Routine 列表持续读取；静态接线与真实计时/Host 验收分开。上述已明确的系统/native 依赖不因本次刷新实现解除，不重启已停止的 Picker/Remote 搜索或重复检查 curated 白名单。
7. U6f 收敛 Routine editor 到原版支持的 Schedule/Webhook/Set by bot；Bot 创建的 interval/once/multi-trigger 仅按 Host 原触发器保留，列表轮询实现已按源码和现有 `routines` read 接口闭合。新增测试仍是未执行源码，后续优先只推进与这些节点无关且现成接口可支持的产品差异。
8. U6e/U6f 实现阶段均已静态闭合，运行验收等待熔断条件改变；本轮筛查未发现聊天/Settings/Workflows 中可安全用现有接口复现官方行为的下一项，不再围绕 Routine 做微改。执行下列 owner handoff 后再选新功能，不能把这些依赖当作已完成。
9. U8b 续作确认并修正 Usage 读数排序这一现成契约支持的差异；该发现补充第8项的阶段性筛查结论，不解除任何 native/OS/运行门禁。下一步只选择有具体源码依据的独立项；已知阻断按下表交接，不重复扫描或为保持运行添加文档微改。
10. U8c 已补 UsageChooser 无读数提示；U8e 静态接线拖动排序，真实指针与UI验收仍受熔断；实时 usage event 仍缺准确事件契约。
11. U2j/U2k/U2l 已静态接入 Advisor 配置、线程链编辑和线程主 Agent 登录/去重。后续不重复这些字段接线；运行状态、switchBack、多登录事件必须先有准确 native 合同，当前仍阻断。继续优先现有读写合同支持的其它 U2/U3 基础功能，运行验收仍受全部既有门禁限制。
12. U8f 已静态接入 Network connector 选择、relay 地址必填、单行输入 Enter 提交及邀请重新生成；不附加官方没有的 URL 校验。其它 U8 账户/Remote、OS 与 native 缺口仍按 owner 清单阻断，运行验收门禁不变。

### 可执行依赖交接清单（当前已知阻断）

本清单归并已审路由与当前 TSX/NSH 声明，不重复启动同方向源码扫描或系统 API 搜索。依赖交付须先进入独立 owner 阶段、冻结精确接口及副作用，再由 TSX 阶段接线；TSX 不能用本地偏好、文本输入、accepted receipt 或轮询猜测替代。

| 行为与官方来源 | 当前缺口 / 最小交付 | Owner 与 TSX 完成门槛 |
| --- | --- | --- |
| Bot 每个线程使用独立 worktree（`BotEditorView.tsx:287`） | U5 投影现提供显式 `gitRepo`；TSX 现按 `!hello.projects && gitRepo === true && !managedWorkspace && threadWorktrees` 为 boolean 显示同 ID Bot 开关，缺字段不推断 | **静态接线待验收**；见 U5.1。运行/Host/UI 验收仍受门禁限制 |
| Bot Fast mode 显示资格与拒绝原因（`BotEditorView.tsx`、`shared/fast-mode.ts`） | U5 投影现提供 `fastModeSupport/fastModeIssue`，agentModels 返回的 `fastMode` 可供所选 Agent 目录能力判断；TSX 已门控显示并保留拒绝信息 | **静态接线待验收**；缺字段不推断 unsupported；见 U5.1。开关不证明 Fast mode 运行成功 |
| Bot `CompactionRow` 的 nearLimit 与自定义摘要阈值（`compaction-options.ts`） | U5 现只读投影 `nearLimit` 与严格 `compactionTokens`；TSX 展示只读 nearLimit、可信预设和有界自定义大小，写入仅沿已有 compaction 字段；不增加 native `BOT_FIELDS` | **静态接线待验收**；近上限值不可编辑/保存；见 U5.1。 |
| Routine Folder 字段由官方 `RoutineEditorView.tsx` 的 `FolderPicker` 选择、清空或保留；保存仅提交选择结果 | 当前 TSX 只有路径文本输入，`saveRoutine.folder` 不等于系统目录选择。既有搜索已停止，不复查猜测 API | **NSH 平台/OS owner** 提供受支持的目录选择器与取消/错误/平台能力契约；之后 **TSX owner** 接真实选择器、清空与旧路径展示，不把手输路径标为 Picker 验收 |
| 线程列表电脑分组用官方 store `hostName`，来源 `hello.name ?? computer.name` 并由 name event 更新 | 当前只读到 Session `hello.name`；缺 `computer.name` fallback 及实时 name-event 更新 | **native Session owner** 冻结当前 Session computer 元数据、fallback 与事件/身份生命周期；之后 **TSX owner** 按同 Session 更新分组并在缺失时不造名字 |
| Marketplace Agent 官方资格为 `available || installed === true || curated === true`（`MarketplaceView.tsx`） | U5 hello 投影现保留显式 boolean `curated`；TSX 按官方谓词筛选，缺失时不满足 curated-only 资格 | **静态接线待验收**；U5.1。真实 catalog/UI 仍未验收 |
| 官方 `ChatWindow` 接收 openBot/openAlert/reviewApprovals/refresh/stopBot 等桌面命令；`WorkingIndicator` 按偏好展开真实 trace steps | 当前 NSH desktop 类型/单窗 TSX 未提供等价命令事件；`Conversation.activity()` 没有官方 steps/activity 明细，普通消息投影不可冒充 trace stream | **NSH desktop/runtime owner** 冻结逐命令事件目标、身份、生命周期与回执；**native projection owner** 只在确有缺失时交付 bounded steps/event；之后 **TSX owner** 接命令分派和 WorkingIndicator，逐命令验证，不造 window event |
| 官方 Workflows 页面集成同屏 Bot chat，并持续展示真实运行/审批步骤（`WorkflowsView.tsx`） | TSX 以 workflow route 和显式 refresh 为主；accepted 仅代表受理，不能替代运行事件/终态 | **native/runtime owner** 明确现有 workflow run/step 更新事件或冻结最小可读增量；**TSX owner** 在保持 workflow/bot/task 目标隔离的情况下接同屏布局、审批和状态；必须以真实 event/terminal evidence 验收，不能加推测性轮询 |
| 官方 `UpdateSettings` 显示支持状态、最后检查、版本/进度/错误并写 auto-check/auto-download（`SettingsView.tsx::UpdateSettings`） | NSH `nsh/updater` 有手动 check/download/install/prompt/shellInfo，但生成声明无等价设置读写/活动状态订阅；单纯加 TSX Switch 会是假偏好 | **NSH updater/runtime owner** 提供同语义 preference/state/change stream 或明确不支持策略；**TSX owner** 只映射真实状态和 setter，保持 Unsupported/Development build 状态准确 |
| 官方 Access/Voice Settings 管理设备访问授权与实时语音入口 | 当前 TSX 只说明实时通话未接入；已有系统听写能力不等同麦克风/屏幕授权或双向通话 | **OS/NSH capability owner** 交付平台权限查询、请求、撤销/拒绝和 call/audio session 生命周期；之后 **TSX owner** 做明确 capability gating/错误恢复，不触发真实设备验收未经授权 |
| Library Bot file 下载 / Open-in-browser（官方 `LibraryView.FileRow` / `ArtifactParts`） | `readFile` 已由 native commit `5b27a4f3e40a291f8c9898c3de4954ad3c8b5e75` 接入，可按当前精确 FileRow 读取与验证 SHA；20 MiB/384 KiB read 合同不提供系统写入。Bot FileRow 保存/下载需独立 OS save contract；Open-in-browser 另需 recent-user-gesture + scheme-fenced API | **Native/OS owner** 分别冻结准确保存、打开 API；**TSX owner** 以真实收据接线。不得将 read-only 算作下载完成，附件不增加原版没有的保存动作 |

**执行约束与退出门槛：**每个接口交付需含准确 schema/缺省/错误/副作用/生命周期、适用 parent 与 owner 隔离路径；有原生字段时还需预算、截断和身份规则。TSX 以单独阶段适配并静态 diff-check 后 commit/push。测试、build、check、fmt、Host、Remote、UI 仍受既有熔断/禁用约束；只有新的非等价验证授权或目标本身获得合法条件变化，才逐项重新评估。未满足门槛的项留在阻断状态，不以源码静态接线替代产品验收。

### 待排序审批候选 — Bot capability read-only projection

- **状态**：三路径 read-only projection 已按精确内容审入 `7ad3d075cf574050406393c1913dde4e5491b490`；TSX 接线由 U5.1 单独追踪，当前源码已实现但尚未提交，任何运行或产品验收仍未进行。U5 projection 本身不扩写白名单或协议，不代表完整 Bot capability parity。
- **候选父基线/路径**：候选 parent `61c54266288e627c21ce5dddf406864b3cf25773`，父提交 `3fb761ae9193e84c7655ababad3c3cfed531a4d0`；建议隔离分支 `codync/native-bot-capabilities-u5-20261209`，隔离 worktree `/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/worktrees/native-bot-capabilities-u5-20261209` 当前不存在。Git 只读核对显示该 parent 不是当前集成 HEAD `142141624617b11927f9d0085e94b5f532da1d12` 的祖先；实施审批不等于批准将整分支合入，任何集成须另审精确路径差异及提交顺序。不得重放非祖先 queue commit `366a220851f2cc6c317ef931f9226b596f569709`；其与当前已集成路径的关系须按集成树实际内容审计，不以相似功能替代 ancestry 证明。
- **候选范围**：只读审查/投影 `nshm/src/bridge/features/schema.rs` 的精确 allowlist hunk；新增 `nsh-client/ext/codync-native/bot-capabilities-projection-contract.md`；`nsh-client/ext/codync-native/feature-contract.md` 只加最小索引。禁止改命令、Runtime、Snapshot 生命周期、TSX、`BOT_FIELDS` 写白名单或其它 native 文件。官方源码行号/完整来源须在开工前从 e5 原始交接逐条复核，本计划不补猜行号。
- **审入证据**：owner 隔离 worktree HEAD=`61c54266288e627c21ce5dddf406864b3cf25773`、parent=`3fb761ae9193e84c7655ababad3c3cfed531a4d0` 与授权相符；owner 仅有三项获批路径变更。三文件 SHA256 分别为 schema `81c25c02cbffeeed7bb01ead4b121cb8ce70012ae3f867fffb5626b859e32878`、新契约 `5e5b9b7798f665f4fdefff7ac8370b988ed32629202a7b4f1b74cb82589f3113`、索引 `1c77b845a7260bc13bd092553707706c5fc70262cdf4d4490c4e81c9bfa46ceb`；集成树重算完全一致。因 native parent 不是集成分支祖先，使用精确三路径内容审查/应用，未 cherry-pick 或合并整分支。仅执行静态 diff/哈希审计；无新增测试源码；测试/build/check/fmt/Host/Remote/UI 均未运行。
- **字段与缺省**：
  - `hello.backends[].curated` 仅保留 Host 明确给出的 boolean；字段缺失不得满足 curated-only 资格。TSX 后续仍需使用官方 `available || installed === true || curated === true`，并保留旧/partial 快照语义。
  - `poll.snapshot.bots[].config.gitRepo` 仅接受 Host 明确 boolean，绝不从 cwd/path 推断。线程 worktree 控件资格须同时满足官方完整门槛：无 `hello.projects` 能力、`gitRepo === true`、非 `managedWorkspace` 且 `threadWorktrees !== null`；截断/缺失值不能解锁。
  - `config.fastModeSupport` 保留 `unknown | offered | unsupported | refused` 原状态，`fastModeIssue` 为 `string | null`；缺失不能被 TSX 解释为 unsupported。Fast mode 目录资格来自 `read('agentModels', …).value.fastMode` 显式 true，不在 `hello.agentModels` 伪造。
  - 只读 `config.compaction`/`compactionTokens` 时保留 Host 实际值；token 窗口必须是有界完整 `{min,max,step,presets}` 整数对象且 presets 有序，异常或超预算时整对象省略，不造默认数值。现有写入 schema 接受的值需与只读投影分开：`nearLimit` 当前被写校验拒绝，`BOT_FIELDS` 是写白名单；本候选绝不新增 `BOT_FIELDS`，nearLimit 写入必须另经 schema 变更审批。
- **预算/截断**：沿用每 Bot 16 KiB、最多 200 Bots、poll 2 MiB 和现有 `truncated` 标记；任何候选字段增加都不得将 partial 数据表述为完整。Computer `hello.name ?? computer.name` 与 name-event 是独立 Session 元数据依赖，不纳入本次 Bot capability seam。
- **依赖顺序与 DoD**：先确认统一计划批准此节点及精确 native parent、owner 隔离 worktree/branch、文件/hunk 范围；native owner 再提供冻结 contract 与内容 hash；集成者基于实际 ancestry/路径差异审入，不 cherry-pick 整分支或 queue 历史；之后 TSX 分阶段接线 curated 过滤、worktree 门控、Fast mode 状态/拒绝提示和 compaction 输入。每一项单独静态审查与提交；运行验证仍由既有门禁清单逐批授权。name-event、nearLimit 写入、Host/Remote/UI 和完整 app 验收均不由本节点覆盖。
- **用户授权记录**：用户在 2026-12-09 明确选择“批准仅限 native 三路径实现与静态审查”。本阶段按批准边界完成并精确审入；授权不包含测试/build/check/fmt/Host/Remote/UI、`BOT_FIELDS` 写入扩展或 TSX 接线。任何后续 Host/产品验收仍须单独审批。

### U5.1 — Bot capability TSX 接线

- **状态**：静态接线待验收；实现提交 `62e82bc1aa65a2367aa4c0ff2c9d89aa6970eecf` 已推送，当前不代表运行或产品验收。未跟踪 `docs/nsh-tsx-remote/` 保持未读取、不暂存、不修改。
- **范围**：消费已集成的 `bot-capabilities-projection-contract.md`：Extensions Agent 官方资格；同 ID Bot 的 threadWorktrees 完整能力门控；Fast mode 目录/Host 支持与拒绝理由；nearLimit 只读呈现及完整 compactionTokens 的预设/有界自定义输入。
- **兼容/安全**：缺失、无效或截断字段不满足资格；`gitRepo` 不从路径推断；fastModeSupport 缺失不当 unsupported；compactionTokens 仅接受 exact bounded object；nearLimit 不加入可写逻辑，原 `editableFields`/native `BOT_FIELDS` 不改；只读字段不进入 mutate body。
- **静态交付定义**：官方谓词与字段映射逐项对照；diff 仅含 TSX 功能文件与本计划；静态检查无空白错误后独立 commit/push。测试/build/check/fmt/Host/Remote/UI 全未运行，不以源码接线视为可运行或产品验收。
- **前置/风险**：U5 native projection 已精确审入 `7ad3d075cf574050406393c1913dde4e5491b490`，底层能力仍未通过当前生成 bindings/Host/build 验收。具体验证门禁只在用户逐批授权后重审。

### U5.2 — Workflows 画布撤销/重做快捷键

- **状态**：静态接线待验收；提交 `d354b2658dd47edb821d9d35fd5e449f90d2af55` 已推送，测试与真实键盘/焦点未验收。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/workflows/keys.ts` 定义画布聚焦且不在输入框时 `mod+z` 撤销、`mod+shift+z` 重做；本阶段不扩展其它快捷键。
- **现有能力与实现**：NSH 0.8.0 custom View 的 `captureKeys/onKeyDown` 已用于同一画布的集合编辑，且键盘文档明确捕获规则不会抢夺 Input 自身编辑键。只在现有 `collectionEditable()` 条件下捕获两个组合键，并委托页面既有 `travel()`/GraphHistory；依赖当前 selected workflow 且保持只读、pending/Unknown 等既有 graphEditable/mutation 门控。
- **边界/验证**：不改 native、工作流保存/API 或历史模型；只静态对照官方快捷键、NSH `captureKeys` 语义与页面 GraphHistory。`git diff --check` 可执行；测试/build/check/fmt/Host/Remote/UI 仍禁止，实际键盘焦点与撤销重做未验收。

### U5.3 — Workflows 画布缩放/适配快捷键

- **状态**：静态接线待验收；提交 `dea9f835d4e9dbd0173ebe6de67d228ababa118f` 已推送，运行/焦点未验收。
- **官方依据**：同一官方 `workflows/keys.ts` 定义 `mod+=` 放大、`mod+-` 缩小、`mod+0` 复位比例、`shift+1` 适配画布。
- **现有能力与实现**：NSH 0.8.0 `View.captureKeys` 使用 canonical keystrokes；复用 WorkflowCanvas 现有 `zoom()`/`fit()` 及 camera transform，仅画布可编辑且已聚焦时处理快捷键，保留当前 pointer/gesture 防并发条件。没有新增状态或协议。
- **验证/边界**：只做静态官方映射与 `git diff --check`；快捷键/窗口实际焦点、跨平台按键和视觉未验收，测试/build/check/fmt/Host/Remote/UI 保持关闭。

### U5.4 — Workflows 画布运行快捷键

- **状态**：静态接线已推送于 `850856179fcaa31ff51abde446aac20943d6be9a`；运行未验收。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/workflows/keys.ts::keyAction` 将画布聚焦时的 `mod+Enter` 映射为 run。
- **现有能力与实现**：NSH custom canvas 捕获 canonical `mod+enter`，委托既有页面 `start()`；该流程保留 workflow ID、graph 校验、草稿保存/冲突处理、mutation outcome 与成功后切换 runs 行为。不新增执行接口、不自动重放 Unknown。
- **边界/验证**：仅在 `collectionEditable()` 的当前 workflow 画布捕获，调用前再验证选中 workflow 与已加载 workflow 身份一致；运行触发由用户快捷键显式发起。仅静态对照与 `git diff --check`，测试/build/check/fmt/Host/Remote/UI 和真实 workflow run 均未执行。

### U5.5 — Workflows 整项复制

- **状态**：TSX 静态实现中；不含运行或 Host 验收。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/WorkflowsView.tsx::duplicate` 使用 `createWorkflow`，复制标题、当前图（节点/边/笔迹换新身份）及脚本源正文，随后打开 Host 返回的新工作流。
- **现有契约与实现**：复用已冻结 `createWorkflow` `{title,graph?,script?,triggers?}` 输入及 canonical workflow ID 回执；TSX 保留图/脚本内容，为图节点与笔迹生成新 ID、按新端点重建边 ID，使用官方 `Copy of …`/160 字符标题规则，并只在成功回执且原选择身份未变化时刷新列表并打开新 ID。没有写 enabled/triggers 等原流程控制状态，也不增加协议。
- **静态审查边界**：复制按钮在当前工作流详情身份匹配、非版本预览及 mutation 未阻断时启用；缺失/失败/未知回执不切换到推测 ID。复制保存的是当前草稿内容，依据官方 graphRef/scriptText 当前编辑值语义。
- **验证/风险**：只做官方源码/既有 schema 静态对照与授权的 `git diff --check`；测试/build/check/fmt/Host/Remote/UI 和实际复制未运行。原始未知图字段依靠结构复制保留；新 ID/边关系及脚本持久化仍待合法运行验收。

本计划记录工作分解，不声称任何阶段通过、全项目完成或百分比覆盖率。

### U8.1 — Remote app 生命周期与 durable receipt 接线

- **状态**：TSX app lifecycle 接线已由 `e20e99658af3a96994b5df1df8c072bcadc9931e` 快进集成并推送到 `codync/nsh-tsx`；静态与定向验证已通过，但不表示 Remote 产品验收完成。
- **接线**：App 创建单一长生命周期 `RemoteSession`，仅使用冻结构建配置调用无 IO 的 `configureRemote`；默认 `activationEnabled=false`，Remote 页面明确显示关闭态，生产 app 不调用 `startRemote`、不读取 Keychain、不恢复账户或访问 Cloud/Host。显式启用路径仅由可注入开关保留，测试使用 fake port，不代表启用 native Remote。应用 cleanup/quit 顺序为回调 unsubscribe、adapter stop、native close、dispose；页面不负责初始化或重新建 session。
- **会话安全**：Remote adapter 按 poll 暴露 durable scope/revision/epoch 与 receipts；读/身份切换按当前 native scope fence。Unknown/pending 保持锁定且不 ACK；仅准确终态在 native `consumeReceipt` 后发 `acknowledge`，未确认则保留锁并禁止自动重试。SSH 继续显示 unsupported。当前没有被证明的跨 RemoteSession 通用 account identity-change event；本接线保持 Remote 关闭，不能据此宣称启用态跨窗口即时失效已验收。
- **验证**：`nsh test tests/remote/app-runtime.test.ts` 3/3、`controller.test.ts` 12/12、`RemotePage.test.tsx` 4/4；`nsh check` 与 `nsh build` 通过。arm64 macOS ad-hoc `.app` 已生成于 `nsh-client/.nsh/out/remote-lifecycle-20261210/Codync NSH.app`，`codesign --verify --deep --strict` 通过，Mach-O arm64，执行文件 SHA-256 `4e52288dd210a3c657f234509a53ed791cb1083f65902875addb4a976bd674bb`。`git diff --check` 无告警；存在 `codync-artifact-view` rustdoc 警告。
- **未验收/依赖**：无真实 Remote start/auth/Keychain/Host/Cloud/回调操作；无可见 UI/截图或用户数据验证；无正式 Developer ID 签名/公证；OS fixture/VM 的系统 picker 与 default-app 验证仍由独立 native owner 阶段负责。本节点通过的是 headless/fake-port TSX 测试与当前机型打包，不是 Remote 运行验收或整个迁移 release。

### U7.1 — Artifact Save as HTML

- **状态**：TSX/native 静态接线完成；Native owner 在隔离分支 `codync/native-library-save-20261209` 提交 `1dbd4d85a4e728b474bd4c42825b6bc4f995b50e`，其 parent 与本集成 HEAD `c0d8db67d0990f1bb87508e3c50c446f54ca8413` 精确一致，按 fast-forward 集成；TSX 接线待真实 picker/文件系统及完整 UI 验收。
- **Native contract**：`Session.saveArtifact(body: unknown): Promise<unknown>` 与 `cancelArtifactSave(requestId,generation): boolean`；请求须严格含 UUID requestId、Bot/generation 及精确 Artifact metadata。Receipt 回显 method/session/request/generation/Bot/Artifact ID 与 outcome，允许 fileName/context/reason/error，但不回显 size/SHA/target；TSX 只据本地请求核验回显身份，不能称 exact content target receipt 已验证。cancel boolean 仅表明取消请求获准，不能强制收起已显示的系统 picker；Future drop 不写文件、取消阻塞 read，但已显示 picker 可能继续展示。TSX 在卸载、返回、Bot/Artifact 改变时显式调用 cancel，不宣称面板已关闭。
- **实现**：`NativeSession`/`FeatureClient` 使用已注入 `NativeSession` 实例，不假设另一个 TS import specifier；App store 只校验回显的 method/session/request/generation/Bot/Artifact ID，不要求 optional context、size/SHA/target 回显；`LibraryStore` 生成单次 UUID、呈现保存/取消/终态并按本地 Artifact 身份拒绝迟到成功回执；`LibraryPage` 提供显式 Save as HTML。只传可信完整 Artifact metadata，不传 destination/path；Bot file 与 open-in-browser 不属于本节点。
- **验证**：`~/.local/bin/nsh test tests/library/save-bridge.test.ts --target macos` 2/2 通过，覆盖不含 size/SHA/context/target 的合法成功 receipt 与 mismatched artifactId 拒绝/取消；`~/.local/bin/nsh test tests/library/store.test.ts --target macos` 12/12 通过。首轮 store 测试夹具 `json` 未定义，修正后当前结果 12/12。`git diff --check` 无告警。`~/.local/bin/nsh check` 退出 1；本阶段 Library 文件诊断已修复，剩余诊断在既有 thread/mainHistory narrowing、BotEditor/advisor、Chat receipt types、Usage/Workflow、多项测试 fixtures 及 official-electron TS 配置兼容，不记作通过。Native owner 报告同 commit `cargo test --offline -p codync-native --lib` 8 项通过和指定 cancellable-read 测试 1 项通过。真实 NSH picker、系统文件写入/overwrite 跨平台、Host、视觉截图和打包仍未验收。
- **剩余 U7 子节点**：Bot FileRow 已有 exact loaded-entry/read eligibility 与完整 SHA 验证，但下载到本地仍需独立系统保存 API；Open-in-browser 需要独立 OS/runtime API，严格验证 recent user gesture 和只允许 http/https/mailto；用户附件遵循官方原版仅图片查看，不新增保存。

### U7.2 — Bot FileRow readFile 与交付验收

- **状态**：TSX read-only 接线已随 `f1f894b9b7dd802399cfdf4344e1ee7d06093b8f` 集成；类型/fixture 修复提交 `1de2bc2a931a01c135448fb0d18c76354d5b2fdb` 与 Artifact static fixture 路径修复 `08ac46029274e86ff087ce89bf967b241cffe47f` 已推送。readFile 不提供本地落盘能力，官方 Bot FileRow 下载仍待独立 native/OS save contract；不可标为下载完成。
- **合同边界**：按 native `library-file-read-contract.md` 使用 `Session.read('readFile',{botId,generation,entryId,fileId,offset})`，Host wire 仍仅 `{entryId,fileId,offset}`；校验 exact entry/file、lease/generation、20 MiB 完整内容、384 KiB 分块和整文件 SHA-256。TSX 仅在当前精确 Library row 预检通过后读；内容读取/哈希正确不构成保存成功。
- **类型/夹具阻断修复**：`nsh check` 在旧快照时存在 TSX 类型诊断；本阶段修复 TSX 泛型/JSON 类型边界、官方 Electron 类型兼容声明、Workflow/Usage/Routine fixture 错误字段及 NSH 交互选择器与 wait 条件。Routine follow-up 改为 Scroll+Each，保留原功能行为；Bot FileRow 支持正确验证零字节完整文件。
- **验证证据**：应用源码提交 `08ac46029274e86ff087ce89bf967b241cffe47f` 后的总测 `nsh test --target macos --jobs 2` 为516项中510通过、6失败：3项为嵌套 Artifact fixture 从主 app 根目录发现/执行时没有按自身 `tests/artifact-view/nsh.json` 的 test-hooks 上下文运行；同4项在该 fixture 目录独立执行后均通过（ArtifactView 1项、Observation 2项、Static 1项，Static 截图路径已固定）。本机 recorder 仅收到 `/control` 与 `/positive-nested-case-20261207`，未收到受限 Artifact 的负向 nested URL。另3项为测试明确只支持 headless 的 keyboard/touch API 在 macOS 目标下拒绝运行；Headless 复验 Collection 8/8、Workflow Links 5/5（共13/13通过）。总测日志 `.nsh/validation-tsx/final-08ac460-macos-tests.log`；孤立 WebKit 用例与 Static 修正结果分别见 `final-artifact-webkit-retest.log`、`final-static-artifact-retest.log`；观察记录见 `final-08ac460-artifact-network-records.json`。
- **最终源码验证**：在 `08ac460` 上 `nsh check`、`nsh build`、macOS package 均通过；仅有 `codync-artifact-view` 缺 rustdoc warning。原始输出 `.nsh/validation-tsx/final-08ac460-check.log`、`final-08ac460-build.log`、`final-08ac460-package.log`。之前默认 headless 全量记录为528项481通过、47失败（大量 screenshot guard 要求平台绘制），在最终 fixture 修复后未重复全量运行；仅复验 headless 专属手势子集13/13。
- **打包**：arm64 macOS `.app` 位于 `nsh-client/.nsh/out/final-macos-08ac460/Codync NSH.app`；从应用源码提交 `08ac460` 构建，之后仅统一计划文档变更。包大小42 MiB、Mach-O arm64、ad-hoc 签名且 `codesign --verify --deep --strict` 通过；执行文件 SHA-256 为 `7e2381589db9f0c835392993ae450993a6d06fc103ef5d43cff0e95e0d5d283a`。可分发压缩包 `nsh-client/.nsh/out/Codync-NSH-macos-arm64-08ac460.zip` 已通过 `unzip -tq`，ZIP SHA-256 `1dab51ea52987987083686ac0f3b0598ba6397361948249bc6fb0370a0aa2d7a`。未启动本地 app；真实 Host/网络行为未验收。
- **仍未验收**：4 项 WebKit fixture 与 Artifact 容器渲染/隔离报告问题待 native/runtime owner 处理；日志提示 screenshot 在进程内绘制、WindowServer 图片为空，故没有真实视觉验收。没有连接真实 Host、执行系统保存 picker、运行生产网络/凭据流程或验证下载安装/升级；不宣称完整 release 完成。

### U0b — ChatWindow SearchPalette 列表搜索

- **状态**：TSX 模块实现、隔离 Shell 验证与类型/build 验证通过；提交前状态。真实 Host、真实桌面命令、可见窗口/截图仍未验收。
- **官方依据**：固定官方源码 `official-electron/apps/desktop/src/renderer/views/SearchPalette.tsx`、`search-items.ts` 与 `ChatWindow.tsx`：搜索内容来自当前侧栏列表（Bots、Threads 或 Workflows），箭头循环选择、Enter/点击打开；非列表页面使用 Bot 搜索；线程按各自 owner 打开。列表项目按名称/描述/上次消息或线程标题/Bot 名过滤。
- **实现范围**：NSH Shell 增加侧栏 SearchPalette 按钮及 `mod+k`；当前 Bots 筛选结果 respect hidden/deleted/archived/pinned/unread，Threads 使用已载入 work rows 与 archive read 并按精确 `{botId,taskId,threadId}` 调用 `openThread`，Workflows 从现有 `workflows` read 打开精确 ID；其它页面回退 Bot 搜索。搜索仅匹配当前已有 TSX 投影，不新增 Host/native API；部分或截断数据明确提示，匹配结果显示限制为前100项。工作流接收初始 ID 后选择对应详情。
- **验证**：`nsh test tests/domains/search-palette.test.ts` 2/2；`nsh test tests/shell/Shell.test.tsx` 8/8（含 Bot 精确选择、跨 Bot 精确线程打开、Workflow 精确打开、非列表页 Bot 回退及 `mod+k`/箭头/Enter）；`nsh check`、`nsh build`、`git diff --check` 通过。测试 Shell 使用隔离 FixtureSession，不访问真实 Host；未运行 Host、Remote、UI可见截图、package 或全量套件。
- **边界**：此项补齐 SearchPalette 页面入口而非整个 ChatWindow parity；原版 desktop `search` command event 和完整窗口菜单仍依赖相应 NSH desktop/runtime 接口，本实现不伪造 command event。SearchPalette 数据范围受当前 Host/Native 已投影 roster/archive/workflow 清单限制，partial 提示不能证明全局数据完整。

### U7.3 — Bot FileRow 保存与 Artifact 系统打开

- **状态**：U7.3 原候选 `d122f5e` 的 TSX/native 实现、`nsh check`、`nsh build`、87 个测试文件的 529/529 测试与 arm64 macOS package 均通过；本轮在 `codync/library-u7-integration-20261210` 新隔离树合入并处理与 SearchPalette/Remote 的计划文档冲突。当前组合的 native crate 24/24、`nsh check`、`nsh build`、arm64 package 均通过；本轮按每个 manifest 的89文件全测为538总计，修复新 Remote 测试无法加载 native import 后，Remote 定向复验19/19通过。全测当轮仍有 Artifact Observation loopback 正向控件超时和 Remote fixture app load error 两项；前者独立复测也超时，后者已修复但未重跑全套。真实 Host、真实 OS picker/default-app 执行仍待独立安全方案及运行验收。
- **集成审计**：真实起点为 `6038b5421ace099c1dd086a25df0a9e35a051e8b`，共同祖先 `1dbd4d85a4e728b474bd4c42825b6bc4f995b50e`。`5b27a4f` readFile 的路径内容已在起点，不重复计为新功能；按精确路径应用 `e19b718` 与 `fa705a0`，只新增/更新 10 条 native 路径，未整分支 merge/cherry-pick。session/lib/open_artifact/bot_file_save/Cargo.toml 及两份新契约与 owner `fa705a0` 内容一致。没有改 owner 工作树。
- **功能**：Library Bot 文件显式保存/取消；20 MiB 上限、零字节支持、无进度 API 不显示虚构百分比、附件不提供保存。FeatureClient 使用注入 Session 的 `saveBotFile`/`cancelBotFileSave`，仅传 exact requestId/Bot/generation/entry/file metadata；回执身份与完整 target 均匹配才显示保存成功。Artifact 显式按钮使用 `openArtifactInBrowser`/`cancelArtifactOpen`；仅报告系统接受，不宣称浏览器已启动。5 MiB Artifact、无 TSX 路径、Viewer 外链仍 fail-closed。
- **生命周期**：Bot/生成代次/列表失效、关闭 Artifact 或卸载时显式取消；cancel boolean 只是请求接受，等待终态；迟到成功/失败不能污染当前视图，关闭再打开同一 Artifact 也不能接收旧回执。没有自动重试、假定 Promise drop 或强制关闭系统 picker。native 的 rename/open 派发后丢回执仍属不确定结果。
- **最终验证**：`cargo test --offline -p codync-native --lib` 24/24；Library io 16、model 7、store 12、adapter 4、OS action 8、page UI 2，共49/49。逐 manifest harness 跑87文件/529测试，529通过、0失败、0跳过；Remote 相关仅 synthetic fixture，无在线端点。最新 `nsh check` 与 `nsh build` 均 exit 0（artifact-view 仍有无 rustdoc comment 警告）。日志根为本隔离树 `nsh-client/.nsh/validation-library-io/`，全套明细在 `full-suite/results.json` 与每文件 JUnit/log。
- **组合包证据**：本轮在合并 TSX/native 代码并拆分 Remote runtime test seam 后重新 `nsh build` 与 `nsh package --target macos --arch arm64`，产物 `nsh-client/.nsh/out/integrated-u7-remote-20261210/Codync NSH.app`，42 MiB，Mach-O arm64，`codesign --verify --deep --strict` 通过；执行文件 SHA-256 `21f7f82425d03bf75b2320e79579c115060743f4ba083fa6a459f8d629a08e1a`。此为当前隔离组合树候选包，ad-hoc、未启动/安装、无 Developer ID/公证。
- **原候选包证据**：`nsh package --target macos --arch arm64 --out .nsh/out/library-io-54aa9e1` 成功。arm64 `.app` 42 MiB，`codesign --verify --deep --strict` 通过，ad-hoc (无 Team ID/公证)；执行文件 SHA-256 `78853db6a3e1be7b9ee3957e3bb32990e63c73bf60d52c4393ea0ad4115aed22`。分享归档 `.nsh/out/Codync-NSH-macos-arm64-54aa9e1.zip`，`unzip -tq` 通过，SHA-256 `ec72cb1d647ecc2397b844433b8a35df70447e07659bf6f40d5acf63010f3d10`。构建对应源码 `54aa9e1`。未启动该 app 或安装，不称公证/发行签名完成。
- **全套验收组织**：`nsh-client/tools/validate-tests.py` 每个测试文件按最近 `nsh.json` 运行，Artifact fixture 得到自己的 test-hooks；仅两份包含 headless-only keyboard/touch 的 ModelAndGestures/Links Model 用 headless，其余 macOS。不跳过测试；逐文件 JUnit/日志和绝对计数保留。旧绝对 screenshot 路径改为本次 cwd 下 `.nsh/validation-tsx/`，避免覆盖旧工作树证据。Artifact loopback recorder 只绑定127.0.0.1:18761，不连接生产 Host/Remote。
- **未验收/OS 最小解锁条件**：fixture 原提交 `4ada27e` 已按单提交精确挑选为 `36f34e4`，其余 owner 分支未合并；修复提交为 `7fb5ce3`。协议隔离测试 20/20 与 `--mode read` 1/1 通过，但这些不执行系统 picker/default-app。运行 OS mode 仍必须使用 disposable macOS VM（断网、无生产凭据、无共享目录/剪贴板/浏览器接力），并人工检查 SHA、取消/覆盖与文件清理；`open_path` 接受不证明浏览器启动/渲染。真实 Host、picker/覆盖/取消、默认应用启动、跨平台替换、正式签名公证仍无证据；Artifact Viewer 外链 recent-user-gesture 仍独立待办。

### 当前整合验收 — Session seams 与 Library OS fixture

- **代码/提交**：`dba354f96c2cb0cb04b1998548d2b83be62171ba` 精确接入 Session computer identity/name-event，`0d748636ae3c9ae1bf298db29a453af5935849cb` 接入 `nearLimit` symbolic write，`fe2ca8a720daab458735ca27c7b0017c798de7bb` 接线 TSX 并更新 U2/U4a 状态。电脑分组消费同一 `poll().snapshot.computer`；busy/closed/无有效身份不复用旧值；nearLimit 仅按 Host 字面值写回，不生成 token 阈值、不改 `BOT_FIELDS`。TSX 定向测试为 computer 1/1、compaction 2/2；`nsh check` 通过。
- **Fixture 修复**：原提交只新增 11 个 fixture/launcher 路径，父 `d122f5e` 已在当前历史祖先；仅精确 cherry-pick 为 `36f34e4`。协议脚本发现 `validate_run_dir` 对仓库内不存在父目录抛 `FileNotFoundError`，修为非严格 resolve 后继续规范路径边界判定；UI 使用 NSH 公开 `Scroll`，不再导入不存在的 `ScrollView`。修复提交 `7fb5ce3`。当前本机存在 fixture 依赖的 `official-electron/host/src/remote/crypto.rs`。
- **隔离验证**：`python3 tools/nsh-library-os-fixture-host-test.py` 为 20/20；fixture `--mode read` 以临时 token/HOME/TMPDIR、仅 loopback Host、`sandbox-exec` 运行 `Read.test.tsx`，1/1 通过，校验 Artifact 与多块/空 Bot file 的身份及 SHA；unexpected requests=0、Host sentinel 未触发。没有运行 `--mode os`。
- **组合全测**：使用 `nsh-client/tools/validate-tests.py` 按最近 `nsh.json` 为 90 个 TSX 测试文件运行，避免主 app 错用 Artifact fixture context；3 个 native OS bridge 测试由专用 sandbox launcher 执行并从通用套件排除，避免默认 Host 访问。首次完整汇总 541 项为 540 通过、1 失败；唯一失败是 Observation positive-control 缺启动 loopback recorder。修复验证器仅在该测试启动绑定 `127.0.0.1:18761` 的 recorder 后，单独复验 Observation 2/2 通过；记录到 `/control` 与 `/positive-nested-case-20261207`，未记录受限 Artifact 的 `/negative-nested-case-20261207`。因此目前 541 个唯一用例均有通过证据（全量其余 539 项通过，Observation 2 项复验通过），但没有在 harness 改动后重跑整套。直接 `nsh test .`/全套 `--target macos` 绕过 per-manifest runner 的失败仅作诊断，不作正式计数。UI runner 仍警告 WindowServer 截图为空，真实视觉 screenshot review 未完成。
- **最新包**：产品源码 `fe2ca8a` 上 `nsh build`、`nsh check` 均通过；`nsh package --target macos --arch arm64 --out /tmp/codync-nsh-fe2ca8a` 生成 arm64 `Codync NSH.app`。`codesign --verify --deep --strict` 通过，签名为 ad-hoc、无 Team ID；ZIP `/tmp/Codync-NSH-fe2ca8a-arm64-adhoc.zip`，SHA-256 `ad505af759380d2ff193e744208e215016122d9e3e17d92cece221ce5e86666f`，已发送用户。此包未启动、安装、Developer ID 签名或公证；fixture 路径不改变产品包。
- **当前未完成项**：U0 全量官方模块矩阵与 U1–U10 的行为/验收尚未闭合；真实 Host/Remote/Cloud/SSH 未验收，Remote 入口继续禁用、SSH 继续标为 unsupported。真实 OS bridge 需 disposable macOS VM 并人工核验；正式发布签名/公证需受信 Developer ID/发行流程。不能把 fixture read、ad-hoc 包或 UI 自动化称为完整迁移完成。

### 2026-12-10 当前 HEAD `527077e` 复验

- **基线**：`codync/nsh-tsx` HEAD/upstream 均为 `527077ea8aead19a9cb1157c740de2c4edc1b5e7`；工作树代码干净，唯一未跟踪项 `docs/nsh-tsx-remote/` 原样保留。SearchPalette `3c0b391197ec332b63ec03c1453c15489c33e23f` 与 Remote lifecycle `e20e99658af3a96994b5df1df8c072bcadc9931e` 均为当前 HEAD 祖先，无需重复审入。
- **全套 TSX 测试**：在 recorder 汇总器修复后的源码上，`python3 tools/validate-tests.py --out .nsh/validation-tsx/full-suite-527077e` 按 90 个测试文件各自最近的 `nsh.json` 执行，汇总 541/541 通过、0 失败、0 跳过、0 failed command。原始逐文件日志、JUnit、`results.json`、`summary.json` 保存在 `nsh-client/.nsh/validation-tsx/full-suite-527077e/`；`summary.json` SHA-256 `5ae9a5f095672fa87cecb60d90de541762f35d47407dff719a8e2d52f844ccb7`。该数不含 3 个独立 native Library OS bridge UI 测试。
- **OS fixture 协议测试**：`python3 tools/nsh-library-os-fixture-host-test.py` 20/20 通过；测试实际覆盖 loopback synthetic Host、临时 dummy token/目录、路由/schema/尺寸/SHA/多块与空文件、拒绝未知目标、OS mode attestation 门槛及 sandbox 凭据/网络边界。它不是系统 picker/default-app 测试；fixture `--mode read` 没有在本轮运行，三个 `Read/CorruptArtifact/CorruptFile.test.tsx` 也未纳入上述 541 项。
- **检查与构建**：`~/.local/bin/nsh check` exit 0，native 三 crates 与 4 个 Rust crate build 通过；`~/.local/bin/nsh build` exit 0，App bundle 生成。两者均有既存 `codync-artifact-view` 导出项缺 rustdoc 注释警告。
- **macOS 产物**：`~/.local/bin/nsh package --target macos --arch arm64 --out .nsh/out/final-527077e` 成功；`.app` 42 MiB、Mach-O arm64，`codesign --verify --deep --strict` 通过，ad-hoc、无 Team ID。执行文件 SHA-256 `4dc74967cbfa64208001d209d0afe9c6e3ae6e3f49d84ae5d186e8edfcc593a5`。未启动/安装，无 Developer ID 签名或公证。
- **OS fixture 精确审计**：`4ada27e97ee6d44c3e69a2a15b7f9b247b34e11f` 非当前祖先，但它的 11 个路径已由当前历史中的 `36f34e4` 与 `7fb5ce3` 修复覆盖，未合入 owner 分支。`Read.test.tsx` 仅验证真实 Session 对 loopback fixture 的 Artifact/多块及空 Bot-file 读取与 SHA；corrupt tests 验证坏数据拒绝。OS `App.tsx` 有 picker 操作 UI，controller 有保存/取消/open 的操作协议，但只有 `--mode os` 才会人工驱动并检查真实系统 picker、保存目标、取消/覆盖与 default-app；本机未运行该模式，故不能将控制器或20项 Python 协议测试当作 OS 验收。必须在断网、无生产凭据、无共享目录/剪贴板/浏览器接力的 disposable macOS VM 手工验收。
- **剩余验收与计划边界**：本次 541/541 只闭合当前组合 TSX suite，不闭合完整迁移。U0 全量文件/路由矩阵仍进行中；U1–U8 仍有真实 Host、数据/账户/Remote 或对应行为验收缺口（Remote 保持关闭，SSH unsupported）；U9 的 Voice/Screen/Tray/Island/Updates/剪贴板及 OS 权限能力有明确未实现/未验项；U10 真实 WindowServer 截图为空，逐页视觉/无障碍审查未完成；U11 仅产出本机 ad-hoc arm64 包，未安装启动、跨平台构建/升级回滚、Developer ID 签名/公证。真实 OS 桥还缺 disposable macOS VM 与人工操作；真实 Host/账户/云需专用隔离 fixture/授权，正式发行需受信 Developer ID 与发行流程。

### 当前 U0–U11 未闭合项与下一动作

| 节点 | 尚未闭合的实质范围 | 可继续的下一动作 / 最小外部门槛 |
| --- | --- | --- |
| U0 | 官方 Electron renderer 全文件与非页面入口的完整逐项 crosswalk；现有页面/局部审查不能代表 inventory 全部 | 按官方 source files 分批映射当前 TSX/NSH contract 与行为；不重复 SearchPalette、Remote lifecycle 已含祖先节点 |
| U1 | 当前 ad-hoc app 尚未实际安装/启动；真实本机 Host 的离线/连接/恢复全生命周期未隔离实测 | 先基于 fixture 或新的可信 loopback Host harness 跑状态生命周期；真实 Host 需独立隔离数据目录、随机 loopback 端口、dummy token 与出网封锁 |
| U2 | 完整 Bot editor/import/export、Folder picker、真实 memory 与 Host 读回仍有差异 | 继续实现有既有字段/receipt 支持的 TSX 行为；Folder picker/API 缺精确 NSH 接口时保持不可用；真实 Bot/Host 只用隔离 fixture |
| U3 | Host send/upload/stream、应用重启后的草稿持久性及系统附件能力未端到端实测 | 先补可证明的 loopback fixture e2e；真实 Agent 凭据/回复和生产 Host 不做，需临时 Host 与合成凭据/数据 |
| U4 | 当前合成测试覆盖列表/分页/队列，但没有真实 Host transcript/events/queue receipt 验收 | 对固定 loopback Host 增加数据驱动场景；真实 Host 会话仍需独立隔离，不因全量 TSX suite 通过而等价 |
| U5 | Workflows 伴随聊天、自动保存/持续状态、完整官方窗口路径及 Host run 生命周期尚未全映射 | 仅在既有 workflow revision/run contract 内继续；视觉 runner、复杂画布及真实 run 需独立环境/窗口验收 |
| U6 | Extensions/Routines 基础功能已接线，但真实 catalog/OAuth/Webhook、folder picker 和受保护 secret 生命周期未验 | 合成 fixture 可继续验证状态/回执；真实 OAuth 或外部服务须单独提供隔离账号/测试端点和授权，不用生产凭据 |
| U7 | Artifact/Bot file OS picker、覆盖/取消、默认应用打开、跨平台保存仍未由系统实际执行；Viewer 外链手势 fence 单独缺失 | 在 disposable macOS VM 断网、无生产凭据/共享目录/剪贴板/浏览器接力运行 OS fixture `--mode os` 并人工核 SHA/取消/覆盖/清理；Viewer 外链先需精确 native recent-user-gesture contract |
| U8 | Account/Cloud/SSH/配对及 Remote 真正启用/即时身份失效未验 | Remote 保持默认关闭、SSH unsupported；真实账户/Keychain/Cloud 需 owner 提供专用隔离租户、假数据与身份切换事件合同，当前不可使用生产登录 |
| U9 | 本轮补入 Tray 的精确 queue stop；实时 Call、Screen、Notch Island、通知/剪贴板真实 OS 投递和自动 updater release source 仍不完整 | Tray 按全套测试和 package 验收；其余按上节 NSH API 对照推进。Screen/Island 等待平台 API；auto-update 等待 release source/签名 roots 与发行 owner，不写猜测逻辑 |
| U10 | 逐页同状态视觉、真实 WindowServer 截图、键盘/读屏/缩放和多平台布局 review 不完整 | 需可见 UI runner/WindowServer 与官方同状态来源；当前 headless test 只计交互逻辑，不计视觉或无障碍验收 |
| U11 | 本机 arm64 ad-hoc 包可构建，但未安装/启动、无跨平台升级回滚及 Developer ID 签名/公证 | 先在 disposable macOS 用户/VM 安装并启动无生产数据版本；跨平台各需对应构建机/OS；正式发布需受信 Developer ID、notarization 账户与发行流程 |

**完成率口径**：按 [`nsh-tsx-u0-inventory-20261210.md`](nsh-tsx-u0-inventory-20261210.md) 的 27 个官方功能 ID 等权计分（每项 1/27）；只有该 ID 的实现、定向回归、所需 native 接线及适用 Host/OS/视觉/平台门槛全部闭合才得分。当前严格完成率仍为 0/27（0%），因为尚无任何 ID 的全部适用门槛闭合；这不抹除部分实现与测试证据。768 个官方文件仅作追溯分母，逐条映射到 ID 或非产品内容，不以文件数或 LOC 计算产品进度。测试/check/build/package/Host/OS/视觉/发行分别报告原始证据，不与功能率混算。

### 2026-12-10 U9 Tray 阶段复验

- **实现**：`nsh-client/src/app/tray-work.ts` 为系统托盘选择仅处于 `working/needsYou` 状态的任务；Bot/task 身份重复、Bot 行不完整、work 截断或全局 projection truncation 时 fail closed。`nsh-client/src/app/desktop.ts` 按 Bot 子菜单展示最多 5 个当前活跃任务的显式停止项，点击时用现有 `createWorkQueue.capture/run(stopWork)` 重验在线状态、selected-context、Session/generation、task eligibility 与精确 owner receipt。此动作只停止该队列任务，不声称停止 Bot 聊天或其他任务；其他任务可在 Threads 页面管理。
- **定向/全量验证**：`tests/desktop-tray/TrayWork.test.ts` 2/2；整套 `nsh-client/tools/validate-tests.py --out .nsh/validation-tsx/full-suite-u9-tray-12907f1` 为 91 个文件、543/543 通过、0失败、0跳过；`nsh check`、`nsh build` 退出 0。逐文件日志/JUnit 在对应 full-suite 目录；仅保留既存 artifact-view rustdoc warning。
- **包**：arm64 `.app` 在 `nsh-client/.nsh/out/u9-tray-12907f1/Codync NSH.app`，42 MiB；Mach-O arm64、ad-hoc，`codesign --verify --deep --strict` 通过，无 Team ID；执行文件 SHA-256 `3d8c6a11f861fd9fca11466632e6a3ccda2bac5dc565a8edb5b9536803d6ea44`。未安装/启动或正式签名/公证。Tray OS 菜单未做真实可见 UI 验收。

### 2026-12-10 U9 聊天图片复制与顺序门控

- **基线/实现**：起始 HEAD/upstream `432d43a0d67654adebbed89dc29da82a4930d471`。按官方 `official-electron/apps/desktop/src/renderer/views/chat/use-image-actions.ts`、`lib/image-clipboard.ts` 与 NSH 0.8.0 `.nsh/types/nsh/index.d.ts` 的 `Clipboard.writeImage(src)` 契约，在 verified attachment preview 上增加显式“复制图片”；保留当前 entry/file/target 与预览验证，图片和消息/线程标题文本写入共享最新请求优先的串行门控，避免慢图片覆盖用户之后发起的复制。没有网络、picker、生产 Host 或凭据调用。
- **定向验证**：原始 image-copy 用例 4/4 通过；后续只针对取消边界新增用例后，`nsh test tests/chat/image-copy.test.ts --junit .nsh/validation-tsx/image-copy-u9-20261210/junit-cancel.xml` 为 5/5 通过，`nsh check App.tsx` exit 0。组件 close/unmount/目标变化会使尚未派发的排队写失效并抑制迟到提示；NSH 没有已派发系统 Clipboard 写入的取消 API，因此正在执行的 OS 写无法撤销，不宣称已撤回 clipboard side effect。拒绝/权限错误由 `writeImage` Promise reject 进入失败提示，未提示成功。日志与 JUnit 在 `nsh-client/.nsh/validation-tsx/image-copy-u9-20261210/`。
- **组合全量结果**：`nsh test --junit .nsh/validation-tsx/image-copy-u9-20261210/full-suite.xml` 运行 578 项，528 通过、50 失败、0 skipped。50 个失败：40 项明确要求带真实平台绘制的截图；3 项 OS fixture UI 等待 loopback fixture readiness（未启动 OS fixture）；4 项 Artifact/WebKit 页面未加载；1 项 ConnectorConfig 滚动控件范围异常；1 项 ThreadModel 滚动控件范围异常；1 项 WorkflowCamera 断言失败。失败均非 image-copy 测试；完整逐项诊断见 `full-suite.xml`/`full-suite.log`，不将其归为全绿或都归咎于环境。当前 harness 纳入 OS bridge 专用 fixture UI 和非 headless screenshot 测试，与此前 543 项 headless 摘要不是同一分母。
- **类型、构建与包**：最终源码 `nsh check App.tsx` exit 0；`nsh build App.tsx --out .nsh/out-image-copy` exit 0；`nsh package App.tsx --target macos --arch arm64 --out .nsh/package-image-copy` exit 0。ad-hoc arm64 `.app` 为 42 MiB；`codesign --verify --deep --strict` 通过；执行文件 SHA-256 `07e89e7eac4d77e5ee280726e14477ce643e45316a4d96f00806b7deb8574119`。没有安装/启动；没有真实系统剪贴板写入、OS/UI截图、Host 或发布签名/公证验收。所有命令日志保存在 `nsh-client/.nsh/validation-tsx/image-copy-u9-20261210/`。
- **状态/边界**：代码级 U9 image-copy 子项有定向回归和可打包实现；完整 ID 仍不计分。NSH `Clipboard.writeImage` 在纯文本剪贴板平台（声明列出的 Android）会拒绝；当前没有真实平台可见 UI 与系统剪贴板实测。Tray 仍未做真实菜单验收；Call/Screen/Island 无等价 API；自动更新仍缺可信 feed/signing roots，均保持各自阻断，不引入外网源。Remote 默认关闭、SSH unsupported，`docs/nsh-tsx-remote/` 保持原样。

### 2026-12-10 U0 runner 失败分类复核

- 不再重跑 578 项 runner。对 2 个 Scroll 与 1 个 WorkflowCamera 失败，仅审原测试、NSH app manifest 执行方式、同一基线之前的逐 manifest JUnit 与官方源。`ConnectorConfig.test.tsx` 的 12/12、`ThreadModel.test.tsx` 的 12/12、`Camera.test.tsx` 的 7/7 在 `full-suite-527077e/` 都有此前通过证据；本次 578 runner 是从客户端根目录以根 app 配置直接 `nsh test`，没有用 `tools/validate-tests.py` 的“每测试目录向上寻找最近 `nsh.json`、非 headless suite 显式 `--target macos`”方式。该工具实现见 `nsh-client/tools/validate-tests.py`。两项 Scroll 错误是该根 runner 下滚动节点报告 `0 of 0` / `40 of 40`，不是 connector/model 断言；Camera 失败出现在切到 empty workflow 后只等待 `workflowId==='empty' && scale===1`，过早读取尚未完成 200ms fit timer 的 `{x:40,y:40}`，而官方 `WorkflowCanvas` 在 ready/viewport 合法后延迟 fit；正确逐 manifest 的既往 7/7 通过。结论：runner/视口时序不匹配，不改产品逻辑或放宽断言。
- 同轮其他剩余失败分类保持：40 项明确要求真实平台 screenshot；4 项 WebKit local document 未加载；3 项 OS fixture readiness 等待（未启动 OS fixture）；这些作为环境门槛保留。没有因失败改参数、改 filter 或重跑同一 runner。其他 1 个 WorkflowCamera 精确为 fit-time assertion 的竞态，已在上段说明；scroll+camera 合计三项非业务逻辑证据已由之前逐 manifest run佐证。
- 27-ID 三层状态矩阵已加在 `nsh-tsx-u0-inventory-20261210.md`；25 项标为部分源码+局部结构测试，SCREEN-01/ISLAND-01 标未实现/无结构测试；27 项均保留各自未闭合真实 Host/OS/视觉/发行门槛，严格率仍是 0/27。Notifications 的官方 Host `alert` 事件与 Native bridge projection 目前无冻结 contract；自动更新可信 feed/roots 不存在；实时 Call 也无等价 API，因此不新增猜测性 TSX 行为或外联。

### 2026-12-10 纯 TSX 群聊创建门槛修复

- `BotEditor` 群聊提交现在与官方 `NewGroupView` 对齐：选择一个 Bot 即可创建或保存群聊，空成员仍拒绝；此前错误的“两名成员”本地门槛已移除。
- 改动只复用现有 `createBot`/`updateBot` 字段和 receipt contract，没有新增 native 字段、Host 推断或生产数据调用；`nsh check App.tsx` 通过。该改动有代码级依据，但没有为 `BotEditor` 新增独立 UI fixture，因此不把它计为真实 Host/UI 验收。

### 2026-12-10 CHAT-02 Composer Return 提交

- **实现**：按官方 `ComposerField.tsx` 的 Return 发送行为，将 NSH 多行 `Input` 配为 `submitBehavior="submit"`、`returnKeyType="send"` 并接入现有 `send()`；NSH契约明确 Shift/Option/Alt-Return仍换行且IME composition Return不提交。未改变发送状态机、草稿、队列或 native contract。
- **结构测试与构建**：`nsh test tests/chat/ChatPage.test.tsx --target macos --junit .nsh/validation-tsx/chat-composer-submit-20261210/ChatPage.xml` 为10/10通过，覆盖 Return发送与 Shift-Return 的多行文本回执；`nsh check App.tsx`、`nsh build App.tsx --out .nsh/out-chat-composer-submit-20261210` 通过。日志/XML位于 `nsh-client/.nsh/validation-tsx/chat-composer-submit-20261210/`。
- **层级/剩余门槛**：这只提供 CHAT-02 源码与定向结构测试证据；真实 Host发送/回执、物理键盘/IME、WindowServer可见UI、OS附件/clipboard未验，完整测试runner和package未重跑。没有将 headless/process screenshot 视作视觉验收；完整runner已知环境失败不重跑。U0 27-ID严格完成率仍0/27。Remote保持默认关闭、SSH unsupported，未跟踪 `docs/nsh-tsx-remote/` 未修改。

### 2026-12-10 CHAT-02 群聊 @成员提及

- **基线/官方对照**：起始 HEAD `fe47087494f99f3910e2e2b24894a624ca9baa51`。官方 `official-electron/apps/desktop/src/renderer/views/chat/mentions.ts` 与 `docs/features/groups-and-replies.md` 规定仅群聊成员参与建议，按 draft 尾部独立 `@partial` 匹配，选择写入完整名称；全名及其空格结束候选，`@all`/`@everyone` 不应被按建议抢先消费。
- **实现/范围**：新增纯逻辑 `features/chat/mentions.ts`，`ChatPage` 只在当前目标仍是选中主聊天、当前 Bot 身份匹配且 `botConfig.kind === "group"` 时，从该群显式 `members` ID 与当前 Bot roster 交叉取名；输入时显示过滤候选，点选或候选活跃时第一次 Return 选中，下一次 Return 发送。对 `@all`/`@everyone` Return 保持发送；离开群聊、切换目标或 roster 不匹配则不显示/不接受陈旧候选。另将 Composer 提示文案改为与已实现 Return 行为一致。
- **定向验证**：`tests/chat/mentions.test.ts` 2/2；`tests/chat/ChatPage.test.tsx` 11/11（含 group fixture 的成员过滤、Return 先选再发）；`nsh check App.tsx` 与 `nsh build App.tsx --out .nsh/out-group-mentions-20261210` 通过。JUnit/log 位于 `nsh-client/.nsh/validation-tsx/group-mentions-20261210/`。没有重跑完整 runner或 package。
- **尚未移植/验收**：未实现官方 suggestion 菜单的 ↑/↓ 高亮、Tab 选择、Escape 暂时隐藏、头像/描述及语音/斜线命令共享列表；当前 Return 选择首个匹配项，需进一步对齐完整键盘交互。fixture 仅模拟显式 group config/成员 roster，不证明真实 Host 配置或群聊路由；无真实 Host、IME、物理键盘、WindowServer视觉/OS验收。CHAT-02 仍为部分实现，27-ID严格完成率不变；Remote默认关闭、SSH unsupported，`docs/nsh-tsx-remote/` 未修改。

### 2026-12-10 CHAT-02 群聊候选菜单键盘与成员信息

- **基线/官方对照**：起始 HEAD `5f77b3e4c1d114e49f4a353da6cc240e914c69f8`。按 `official-electron/apps/desktop/src/renderer/views/chat/ComposerMenu.tsx` 与 `use-composer-menu.ts` 对齐 ↑/↓ 循环高亮、Tab/Return 选择、Escape 隐藏到草稿变化、光标不在末尾时不劫持编辑键；群聊规则见 `official-electron/docs/features/groups-and-replies.md`。
- **实现**：NSH `Input.captureKeys`/`onKeyDown` 处理 ↑/↓/Return，活动期 `keymap.bind("tab"/"escape", ..., { when:"always", overFocused:true })` 处理 Tab/Escape；只在输入有焦点、候选存在且未组字时生效，方向键/Tab/Return另受光标末尾门控，Escape可从任意光标位置隐藏。输入失焦、composition开始、无候选或目标离开作用域时解绑/让回原生输入。方向键循环高亮，指针悬停同步高亮，点击选中后焦点回到输入。第一次Return选当前高亮，完整成员名和 `@all`/`@everyone`仍由原提交行为发送。
- **成员资料**：`ChatBot`仅补可选description/avatarColor/avatarShape，Conversation从已投影 Bot config读取；候选行呈现描述与带官方色值/形状圆角的首字母头像，不声称复刻官方点阵角色或customIcon。作用域验证当前目标是主聊天、`client.botId()`/config id/target id一致、群 `kind`明确、成员来自显式配置并可在当前 roster 唯一找到；点击时再次验证目标与成员仍有效。
- **验证**：`tests/chat/mentions.test.ts` 3/3（过滤、选择策略、焦点/光标/composition/modifier门控）；`tests/chat/ChatPage.test.tsx` 12/12（方向键改变候选、Return先选后发、Tab选中、Escape在编辑改变后重显、过期Bot config与线程作用域不展示）。最终 `nsh check App.tsx`、`nsh build App.tsx --out .nsh/out-group-mentions-menu-20261210` 通过；日志/JUnit在 `nsh-client/.nsh/validation-tsx/group-mentions-menu-20261210/`。完整runner/包未运行；非UI可见测试的进程截图不是WindowServer视觉验收。
- **Slash 共用边界**：官方 `ComposerMenu` 的确共用slash/member列表；本次不接slash。官方Host在 `official-electron/host/src/hub/sync.rs::bot_json` 派生 `agentCommands`，而当前 Native `feature-contract.md`/`schema.rs::BOT_FIELDS` 与TSX Bot投影没有这个派生字段；技能目录之外的Agent命令数据无法可信显示。用户明确不改native/Host，因此不伪造或猜测命令；需未来单独冻结只读投影后，才可共用候选菜单接入 slash。
- **边界**：真实 Host 群成员/发送路由、物理键盘/IME、WindowServer头像视觉和平台验收未做；官方点阵头像/customIcon仍为视觉差异。CHAT-02依旧不计完整ID分，27-ID严格率不变；Remote默认关闭、SSH unsupported，未跟踪Remote材料未修改。

### 2026-12-10 CHAT-02 图片附件按需内联预览

- **基线/官方对照**：起始 HEAD/upstream `f756a528ba1839208b19672cc6a756a7afafd5f7`。官方 `official-electron/apps/desktop/src/renderer/views/chat/Attachments.tsx::AttachmentList` 将图片作为内联缩略图并可打开大图；普通附件保留文件卡片。
- **实现/范围**：在 NSH `ChatPage` 的附件行增加按需展开/收起已验证图片、内联复制入口；沿用当前 `readAttachment`、`PreviewRequest` 与完整 target/entry/file fence，未扩 native/API/Host wire。文本附件继续走既有对话框预览。此为按需加载适配，不声称官方自动预取缩略图的性能/视觉完全等价。
- **验证**：新增 ChatPage fixture 用合成图片和 fake Conversation port；内联展开与收起断言通过。`nsh test tests/chat/ChatPage.test.tsx` 为 12 passed、1 failed、0 skipped；唯一失败是原有 thread-quote 测试的 `app.screenshot` 要求真实平台窗口绘制，按runner提示需 `--target`，本阶段未为截图改参数重跑。`nsh check App.tsx` 与 `nsh build App.tsx` 通过；artifact-view 缺 rustdoc 注释 warning 保留。真实 Host 图片读取、系统 Clipboard 权限与窗口视觉未验。
- **交付**：功能与U0矩阵更新在 `e5d75ea39d2c584dc1789b997ac0c1bd0350048f`；分支 `codync/nsh-tsx` 已推送并与 upstream 同步。未跟踪 `docs/nsh-tsx-remote/` 未暂存/修改。
- **后续依赖**：slash command 官方证据为 `official-electron/apps/desktop/src/shared/models.ts::Bot.agentCommands`、`AgentCommand` 与 `normalizeBot`，消费端 `renderer/views/chat/slash-commands.ts`；已请 e5 原生 owner 只读核权威 Host/ACP 来源、NSH生成声明缺口、精确字段预算和身份 fencing，收到冻结契约后才接线。当前不透传 raw、不猜命令，也不访问生产 Host/Remote。

### 2026-12-10 CHAT-04 Host 初始线程说明

- **基线/官方对照**：本阶段起始 HEAD/upstream `7f201cbd974f10498a0061ac7fb873bf31e07aee`。官方 `shared/threads.ts::isTold` 用 `kind=user` 与 `data.from=host` 识别 Host 注入指令；`shared/work.ts::threadEntries` 折叠第一条；`renderer/views/chat/ThreadChat.tsx::Told` 控制展开，后续 Host 指令作为引用文本展示。
- **实现/范围**：仅对当前线程且 entry.botId 与 threadId 相符的条目应用上述呈现；首条可展开/收起，后续 Host brief 作为可选择文本显示。没有改变消息读取、游标、发送或 native contracts。
- **验证**：`nsh test tests/chat/ThreadBrief.test.tsx` 1/1；`nsh check App.tsx` 与 `nsh build App.tsx` 通过。fixture使用合成 thread rows，不证明真实 Host transcript；未运行受平台限制的 screenshot 用例或完整测试runner。
- **状态**：U0 inventory 已更新 `CHAT-04`，完整真实 Host/历史门槛保留；不改变27-ID严格率。Remote仍默认关闭、SSH unsupported，`docs/nsh-tsx-remote/` 不变。

### 2026-12-10 BOT-02 群聊默认名称

- **基线/官方对照**：本阶段起始 HEAD/upstream `5c144731d6a5ea7f8eb1156094f6ae101c0cd0c4`。官方 `bots/NewGroupView.tsx` 和 `GroupEditorView.tsx` 均按已选成员顺序以 Bot 名称生成 `defaultName`；空用户输入时提交该值。
- **实现/范围**：NSH `BotEditor` 为新建与编辑群聊补齐同一 fallback；显式输入优先，成员名称无法从当前 roster 得到时继续拒绝空值。只复用冻结 `createBot/updateBot` 的现有字段，不加 native seam。
- **验证**：`tests/bot-group/GroupName.test.ts` 2/2；`nsh check App.tsx` 与 `nsh build App.tsx` 通过。仅测试纯逻辑函数，没有真实 BotEditor UI 或 Host mutation 证据。
- **状态**：BOT-02 U0 矩阵已更新；其余群聊 CRUD、导入冲突、FolderPicker、真实 Host 读回仍未闭合；本阶段不改变27-ID严格完成率。截图/冻结 runner未运行。

### U2x — BOT-01 不完整 roster 空状态

- **状态**：TSX 已实现并定向验证；U2 仍进行中。
- **基线/来源**：起始 `codync/nsh-tsx` HEAD/upstream=`b0fbeb3c15bedde2bb7b3eced46c1171a7e62966`。官方 Bot roster 依 `pinned` band、`position`、`lastAt` 排序（`official-electron/apps/desktop/src/shared/models.ts`、`renderer/lib/computer-roster.ts::rosterOrder`）；当前 NSH poll 不投影 `position`，排序写入亦无冻结 native contract，本阶段不猜实现或扩 native。
- **实现**：`MainWindow` 对空但不完整的 Bot 投影显示明确不完整状态和手动刷新入口；仅完整在线投影显示“没有匹配的 Bot”，未连接仍展示离线状态。只复用现有 `rosterIncomplete` 与 `store.refresh()`。
- **验证**：`nsh test tests/shell/Shell.test.tsx` 9/9；`nsh check App.tsx` 与 `nsh build App.tsx` 通过（939.4 KB JS、3.7 MB bytecode）。隔离 fake Session，不代表 Host/SSE、真实 UI screenshot 或 package 验收。
- **剩余**：BOT-01 真实 roster/SSE 和 position 拖放需 native 精确读/写契约；agentCommands 只读投影等待 e5 独立交付。Remote默认关闭、SSH unsupported，`docs/nsh-tsx-remote/` 不改。

### U3x — CHAT-01 引用跳转按需读取旧页

- **状态**：TSX 实现、定向测试/check/build通过；真实 Host history 仍未验。
- **依据**：官方 `renderer/views/chat/ChatRows.tsx::QuoteRow` 支持点引用后定位原消息；本客户端已有冻结 `feature-contract.md` mainHistory 分页契约及 `Conversation.loadOlder`，不需要新 native API。
- **实现**：显式点击未载入引用后顺序读取最多20个旧页，命中 exact entry ID 后滚动；target/组件身份变化后不再发后续页，失败、无进展、无更多历史和页数上限均停止并提示。没有重试或越过 cursor/window/journal 规则。
- **验证**：最终实现复验 `nsh test tests/chat/QuoteJump.test.tsx` 1/1；`nsh check App.tsx`、`nsh build App.tsx` 通过（940.7 KB JS、3.7 MB bytecode）。隔离 fixture，不代表真实 Host/SSE 或大历史 WindowServer 体验；full runner/package 未运行。
- **剩余**：CHAT-01 与27-ID严格完成率不变；真实分页/event stream、滚动稳定性和屏幕阅读器验收未闭合。U0 矩阵已同步。

### U3y — CHAT-01 发送后恢复最新消息跟随

- **状态**：TSX 实现及本地定向验证通过；Host/可见平台验收未完成。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/chat/ChatLog.tsx` 明确“用户发送的消息会将聊天带回最新”，而普通内容增长不会擅自改变用户是否跟随最新的状态。
- **实现**：`ChatPage` 观察最后一条消息的精确 entry key；新增末条 user message 时清除“回到最新”状态并调用现有 NSH `ListRef.scrollToEnd`。其它消息增长仍由 `maintainVisibleContentPosition` 处理，不强制将阅读旧历史的用户拉到底部。
- **验证**：`nsh test tests/chat/AutoFollow.test.tsx` 1/1，`nsh test tests/chat/QuoteJump.test.tsx` 5/5；`nsh check App.tsx` 与 `nsh build App.tsx` 通过（941.1 KB JS、3.7 MB bytecode）。Fake ChatFixture，不代表真实 SSE、Host或 WindowServer滚动；全量runner/package未运行。
- **剩余**：完整 CHAT-01 与27-ID严格完成率不变；真实消息时序、历史窗口滚动、可访问性依然未验。

### U3z — CHAT-03 Agent slash command 候选

- **基线与 native 投影**：集成分支基于 `20a54049fc5321b9b635dc2d31754b2243440bcb`；精确挑选 native `b9824c1c6210338648336aab3ede9cac14640822`，其 parent `7448da439f1c0afa0092e9b36ad1c8d4cacc36b9` 是基线祖先。Native合同 `nsh-client/ext/codync-native/agent-commands-projection-contract.md` 规定仅白名单 `name/description/hint`、保序、缺失兼容空、非法列表整体省略，并沿用既有投影预算。
- **实现**：新增 `chat/slash-commands.ts` 严格解析并过滤 `/query`，在在线当前 Bot Composer 展示候选；依官方语义，同一 Bot 的主聊天及线程可用 Agent 命令，群聊、离线、陈旧target和非法数据不消费。支持上下键、Tab、首个 Return 补全；精确命令第二次 Return 才发送；Esc关闭。点选前再次验证当前 Bot/config与候选仍有效。
- **验证**：`nsh test tests/chat/slash-commands.test.ts --target macos` 4/4；`nsh test tests/chat/AgentCommands.test.tsx --target macos` 4/4（群聊拒绝、所属线程可用）；`nsh check App.tsx` exit 0；`nsh build App.tsx --out .nsh/out/agent-commands-test` exit 0，产物 JS 946.5 KB、bytecode 3.7 MB。新增 native 边界测试后 `cargo test --offline -p codync-nshm projection::work_projection_tests` 6 passed / 305 filtered，`cargo check --offline -p codync-nshm` 通过（4 crates compiled）。构建保留 artifact-view rustdoc warning；macOS host 忽略未支持的 `Tokens` capability。测试是隔离UI fixture，不是实时 Host/ACP、OS键盘或视觉验收。
- **状态**：CHAT-03 slash command 本地接线子项完成；27-ID严格完成率仍为 `0/27`。真实 ACP命令变更/Host poll、可见UI/可访问性门槛未验。Remote默认关闭、SSH unsupported；未跟踪 `docs/nsh-tsx-remote/` 未触碰。

### U3zz — CHAT-03 本地已安装 Skill slash 候选

- **官方/契约**：官方 `renderer/views/chat/slash-commands.ts` 将 Bot 显式启用的 Skill 插入为 `/<skill-id> `。实现只用冻结 `feature-contract.md` 的 global `skills {}` 本地公开元数据 read，不走联网 `marketSkills`，不读取 Skill 指令正文。
- **实现**：Chat目标内以 `createRead` 做带生命周期/迟到响应保护的本地 Skills读取；候选需同时命中当前 Bot `config.skills` 与已安装条目，支持按 ID 或名称筛选，但始终插入精确 ID。非法/缺失元数据 fail closed；群聊成员Skills不猜。
- **验证**：slash纯逻辑 5/5、AgentCommands交互 5/5、mentions纯逻辑 3/3；`nsh check App.tsx` 与 `nsh build App.tsx --out .nsh/out/chat-skills-slash` 通过（947.6 KB JS、3.7 MB bytecode）。构建留存已知 rustdoc警告；fixture Skills read 不是真实 Host，未做实时窗口、IME、视觉或 package验收。
- **剩余**：只完成已安装 Bot Skill候选子项；官方群聊多成员聚合、Fast mode/side built-ins未接，需基于各自完整数据/行为合同另做。CHAT-02及CHAT-03总体仍部分实现，27-ID严格率维持 `0/27`。

### U3zzz — CHAT-03 Handoff / AgentSwitch notice 呈现

- **合同审查**：官方字段来自 `shared/models.ts::HandoffCard/AgentSwitch`，呈现参考 `renderer/views/chat/HandoffNotice.tsx`。现有 chat entry `data` 提供这些字段；无需新增 API 才能静态展示，但编辑 handoff、Keep、继续链等 action 不属于只读数据合同。
- **实现**：`features/chat/handoff.ts` 对已知 handoff status、Agent身份及可选 carried 文本做严格投影；`ChatPage` 显示 status/身份，并要求显式展开/收起携带文本。未知状态或缺身份字段不进入专用卡片，走普通 notice。没有将 Skill slash 插入文本说成命令执行，也没有添加任何 transfer/continue action。
- **验证**：`nsh test tests/chat/handoff.test.ts --target macos` 2/2；`nsh test tests/chat/HandoffNotice.test.tsx --target macos` 1/1；`nsh check App.tsx`、`nsh build App.tsx --out .nsh/out/chat-handoff-notices`通过（951.4 KB JS、3.7 MB bytecode）。`ThreadBrief.test.tsx` 同轮先前通过1/1。隔离fixture并非真实Host/可见窗口验收。
- **未闭合**：draft handoff 编辑/keep、Continue chain 的准确动作合同与结果生命周期、真实Host事件及视觉/a11y仍未完成；CHAT-03和27-ID严格率不变。Remote默认关闭、SSH unsupported，`docs/nsh-tsx-remote/`不触碰。

### U3zzzz — CHAT-02 群聊 Skill slash 候选

- **基线**：`codync/nsh-tsx` HEAD/upstream `7701b15361becafd79a1f5c926e7fa72783c406a`；预存未跟踪 `docs/nsh-tsx-remote/` 保持不动。
- **官方依据**：`official-electron/apps/desktop/src/renderer/views/chat/slash-commands.ts` 群聊候选聚合群成员已启用的 Skills；Agent command 不属于群聊。Skill候选来自已安装清单，选择只插入 `/<skill-id> ` 文本。
- **实现**：Conversation 只读 Bot roster rows增加已投影 `config.skills`；group成员 IDs必须显式、无重复，且每个成员唯一解析并有有效 skills 数组，才聚合本地已安装Skill候选。缺失/不完整成员元数据时 fail closed；没有改 Native/Host API或把插入文本称作执行。
- **验证**：slash逻辑 6/6，`AgentCommands.test.tsx` 5/5；`nsh check App.tsx`、`nsh build App.tsx --out .nsh/out/group-skill-slash-20261210`通过（952.2 KB JS、3.7 MB bytecode）。UI是隔离fixture，不是实时Host、IME或WindowServer视觉验收。
- **边界**：此子项不改变27-ID严格完成率。CHAT-03 handoff draft edit/Keep/Continue仍待当前 native/Host action白名单和安全receipt核实；不猜方法。Remote默认关闭、SSH unsupported，未跟踪Remote材料原样保留。

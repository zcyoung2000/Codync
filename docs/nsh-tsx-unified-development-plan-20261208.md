# NSH TSX 全项目统一开发计划

日期：2026-12-08
官方行为基线：`official-electron/`，desktop `2.56.0`，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。
客户端框架基线：仓库锁定的 NSH `0.8.0`。
计划基线：`codync/nsh-tsx`，HEAD 与 `origin/codync/nsh-tsx` 均为 `95b99b704e3e9a3cf24486c38b98b661d6bdb7b0`。工作树只剩此前未跟踪的 `docs/nsh-tsx-remote/` 交付审计材料；本计划未改动该目录。

本文件是当前实施的统一调度与状态索引，不替代官方逐文件索引、功能 ID 矩阵、阶段证据和 frozen native contract。旧文档如有进度冲突，先以当前集成分支源码/提交、对应冻结交付物及原始验证日志核实，再更新状态；不得从 checkbox、页面存在或静态 patch 推导完成率。本计划不估算百分比或工期。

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

- **状态**：进行中；追踪基线 `aa07388` 已提交/推送。U0a 已校正当前 native/TSX 集成摘要和旧文档入口；U0b 全量逐文件/路由核对仍未完成。后续节点可在其具体依赖已核实后执行，不把 U0a 外推为全项目审计完成。
- **范围**：锁定官方 Electron/NSH 版本、当前分支与 native 集成提交；逐项交叉核验 `nsh-migration-inventory.md`、`nsh-migration-plan.md`、`nsh-ui-parity.md`、`nsh-tsx-status.md` 和阶段 HANDOFF/日志。纠正“未接入/待 native”与已提交代码不符的陈述，不删除历史证据。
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

- **状态**：进行中；基础 roster/搜索/折叠、隐藏/恢复保护、模板预填和若干配置能力已接入；完整 editor/import、lead 契约后的行为验收及 memory 写入范围不完整。
- **范围**：`BOT-01/02/03`，Bot/群聊创建与删除、身份稳定选择、分组/排序/隐藏、模板/导入冲突、folder/worktree/model/options/permission/connectors/skills、自定义图标、memory 文件和状态。
- **前置**：U0；隐藏需投影中可信 `bots[].lead`（只能显式 `false` 才允许隐藏）；写操作必须沿冻结 `FeatureClient` contract。
- **完成定义**：逐项按官方菜单/字段/schema 完成，可编辑字段读回准确；unknown、截断、offline、权限拒绝不伪成功或覆盖已有值；memory 的 read/write 能力、来源与版本边界明确。
- **验证/风险**：真实 Host 与生成 bindings 仍未整体验收；文件夹 picker、导入/导出、完整高级表单及真实 memory 生命周期单独记录。不得猜 `ownFolder` 等缺失投影。

### U3 — 主聊天、消息、历史、发送与附件

- **状态**：已接线待验收；TSX 主聊天分页状态层与 final `mainHistory` bridge 接入，支持可信窗口/journal 的静态状态逻辑；聊天发送、草稿、停止回执、附件暂存等多项基础路径有源码和局部隔离证据。最终 native 绑定、统一类型及真实 Host E2E 未验收。
- **范围**：`CHAT-01/02/03` 的基础路径：主聊天首载/refetch/分页/SSE/撤回、正文/队列发送与失败恢复、停止原请求审阅、草稿/引用、文件选择/切片上传/发送/移除、状态卡和基础 markdown/trace/permission/decision。
- **前置**：U0；精确 `mainHistory` typed read + window/journal contract；NSH `File`/`Uint8Array` 与 Session upload declarations；保留 Session/Bot/selection/history generation 身份。
- **完成定义**：成功 refetch 仅在新窗口成功后替换旧缓存；失败保留旧页；每个 Bot 连续消费有界 journal；缺口/overflow 取消迟到页并安全重基；发送/停止结果按 terminal receipt 显示；附件只消费一次，Unknown 不重发，失败草稿可显式恢复/放弃。
- **验证/风险**：main-history 的 15 项 TSX 与 7 项 native 新增测试均未运行；历史、统一 check、Host/截图等熔断保持。草稿、发送、附件的局部 QuickJS 证据不等于当前生成 bindings、磁盘持久性、Picker、Host 流式或真实发送可用。附件 picker/系统保存/剪贴板不得用路径输入替代 OS 行为。

### U4 — Threads 列表、线程 transcript 与 task queue

- **状态**：已接线待验收。`threadHistory` 与 work-queue frozen native commits 已在集成历史；队列五动作的 TSX explicit-owner bug 已修复并推送；列表过滤/分组/折叠/排序已实现。线程分页末轮有失败且修正后未复跑；队列 12 项 TSX 与 11 项 native 测试未执行。
- **范围**：`CHAT-04`, `THREAD-01`：跨 Bot 行身份、列表筛选/分组/排序、打开线程、transcript 旧页/合并/失败保留，First/Start anyway/Cut in/Stop/Retry 与确认/receipt/Unknown。
- **前置**：U0；冻结 `threadHistory`/work-queue contracts；显式 owner/task 唯一性；session/generation/context fencing；不同 Bot 的独立锁。
- **完成定义**：每个 row action 按官方资格复核最新 owner/work；五个 queue method 必须保留明确 `botId/taskId`，允许目标 Bot 与 selected chat 不同或当前无选中聊天；提交后的回执仍属于原 request/scope，Unknown 不 ACK、不重放。
- **验证/风险**：native work-queue 源码已冻结集成，不能以此声称当前二进制/Host 可用。线程列表同状态/同时间排序已修为保留 Host source order，回归用例未运行。官方文件夹/电脑分组和 active 排序依赖字段及会话元数据；按 U4a 字段矩阵冻结后再接入，不合成字段或扩大产品语义。

#### U4a — 线程列表分组/排序兼容与投影

- **状态**：U4a.1 官方语义与当前 TSX 兼容审查已完成；U4a.2 已批准且 native owner 实施中，TSX 新分组/排序未开始，仍等冻结交付。审查依据为 official Electron desktop `2.56.0` 的 `shared/work.ts::threadSections/normalizeWork`、`renderer/views/ThreadsPage.tsx` 及 owner 字段事实；既有 queue commit 只含 queue/source.id/startedAt 能力，不含本节点新增字段。
- **基线/owner 门禁**：已批准 parent 固定为 `3fb761ae9193e84c7655ababad3c3cfed531a4d0`，approval `07468e7c-5825-42e0-a450-2d7f20c6671b`。`bbac8b4af3fcf81ca12f6964cef4184640d8b4e2` 不作为父基线。native `codync/nsh` owner 树的 18 个既存未提交路径不触碰、不重置、不复制；实现只能在获批的新隔离树进行。`17090ea` 及后续集成提交不改变固定 parent；后续审入仍须核对实际 HEAD 与三文件差异。
- **字段兼容矩阵（审查输入，非冻结 native 实现）**：
  - `Bot.config.cwd`：已存在的公开 config 字段；官方展示值遇 `managedWorkspace` 为空。不可用它填充 `work.folder`，不得把托管路径泄漏为 Bot 的展示工作目录。
  - `work.ownFolder`：候选新投影仅 Host 真值发 `true`；缺失按官方 normalize 为 `false`。只能据显式标记分类，不能按路径/ cwd 推断。
  - `work.folder`：候选新投影仅 Host 能确认当前线程目录时提供；缺/空归一为 `null`，gone/removed worktree 的旧目录省略，不从 Bot.cwd、旧缓存或 task 文本补值。
  - `work.worktree`：候选新投影仅 live worktree 输出成对 `{branch,path}`；缺任一字段、worktree 已移除或 path 单独出现均不得推断 worktree；不输出内部 cwd/base。
  - `work.source`：现有 `source.kind/id` 可包含 `routine`/`request`。Routine 分组键只用 `source.id`，id 缺失时回退 `task.title`；Request 不使用其 id 做 routine 分组；own/user source 可缺省。
  - `work.createdAt/source.id/startedAt`：owner 报告在已冻结 queue 投影已有，后续仍须用批准后的实际 native 基线复核，不能由此推断新字段已存在。
  - `work.endedAt`：候选新增，允许空/缺省；官方 active 时间键为 `endedAt ?? startedAt ?? createdAt`。严禁用 `updatedAt` 替代。
  - `computerOf`：不属于 Bot/work；官方取所属 store `hello.name ?? computer.name` 并由 name event 更新。TSX 需从 Session/computer 元数据提供；native `hello.name` 可读不等于 name-event 实时更新已接线。缺失时不得以 Bot 名或默认字符串冒充电脑身份。
  - **完整性/截断**：保留 poll `truncated`、Bot `truncated`、`workTruncated` 及预算标记。partial roster/work 不能宣称完整分组；截断路径不可作精确分组身份，不可隐藏、吞并或清除原截断状态。当前 `ThreadRow` 动态 `JsonObject` 与 `collectThreads` 不形成专用字段验证/完整性矩阵；队列动作的截断防护不等于列表分组完整性。
- **官方分组与排序语义**：分组选择须扩展为官方 `folder | bot | computer | none`；排序应允许 `status` 与 `active` 同时开启，而非互斥 `status | created`。needsYou 仍单列置顶；组内 status 顺序 working、waiting、ended，再按 active key（endedAt/startedAt/createdAt）或仅 createdAt 排序。Folder 模式优先级为 routine → ownFolder → 普通 folder；普通 folder 仅当有有效 folder、无 live worktree 且 `folder !== owner 展示 cwd`。Routine 缺 id 用 title 回退，request source 不变成 routine。Worktree 线程不因 worktree path 另造 folder 组。Folder/routine/no-group 的组顺序跟随已排序 rows 中各组首次出现；bot 组按 roster 首次出现顺序，computer 组按 roster 中 computer 首次出现顺序，去重但不按名称/路径排序。已有 needsYou/状态过滤与 query 在分组前应用的客户端行为应保留，并确认不会让 partial roster 的组看起来完整；不凭空引入原版没有的过滤规则。
- **当前 TSX 兼容面（HEAD `e16314296b0963203a33c55162493a4f0cae0a82`）**：`thread-list.ts` 仅有 `ThreadGrouping = bot | none`、`ThreadOrder = status | created`；`threadSections` 先按现有 filter/query 过滤，再以 status + createdAt + sourceOrder 排序，分出 needsYou，bot groups 从 roster source order 产出。`ThreadRow.task/owner` 是 `JsonObject`；`collectThreads` 合并当前 Bot work 与 older entries 并按 owner/task 去重。`preferences.ts` 当前只接受旧 enum，非法值使偏好恢复报错；扩展时必须保留 `bot/none` 与 `status/created` 旧值映射/兼容，不能使旧保存值失效。当前无 folder/computer/active UI 控件及字段专用 normalizer。新实现应先集中把公开投影字段归一为 typed row/context，并保留 source order 作为同排序键稳定平局，不把不可信/截断条目升级为精确分类。
- **依赖节点与顺序**：
  1. **U4a.1（完成）**：只读核对官方排序/分组与当前 TSX 类型/偏好；产出本节矩阵，不改 TSX/native 代码。
  2. **U4a.2（已批准，native owner 实施中）**：主会话已批准 approval `07468e7c-5825-42e0-a450-2d7f20c6671b` 的准确 parent、隔离路径和三文件权限。owner 仅扩只读 projection 白名单及合同文档；不改 schema/命令/Runtime/Snapshot/native 导出/TSX，不做 raw object passthrough；维持每 Bot 16 KiB、work 最多 200、poll 2 MiB 与所有截断标记。纯投影 `cfg(test)` 测试源码可随获批阶段提交，执行仍为 0；最终交付仍需冻结 contract、patch/hash、manifest、commit 和未运行测试清单。
  3. **U4a.3（未开始）**：独立审 native parent/patch/manifest/hashes 与当前集成 HEAD 的真实 ancestry/逐路径冲突；准确适用才单独审入，不 merge owner 分支，不改 owner 工作树。
  4. **U4a.4（未开始，依赖 U4a.2/3）**：TSX 增加 typed normalization、组合排序、分组控件/持久化及 computer Session context；兼容旧偏好、null/missing、managedWorkspace、live worktree pairing、request/routine、截断/partial 与 roster order。未满足时保持现有 bot/none、status/created，不回退猜测值。
- **完成门槛**：contract 精确冻结字段来源、缺省/null/removed、worktree pairing、Session name 更新、partial/截断预算和稳定组序；native patch 经获批基线与逐文件哈希审计；TSX mapping 与官方语义逐项对应；合法验证目标、依赖闭包和副作用在执行前审核并获得授权。当前所有 build/check/test/fmt/Host/Remote/UI 均禁止，不以本计划更新重置预算；阶段如无法合法验证须标“静态接线待验收”，不可宣称列表完整或 parity 完成。

##### U4a.2 已批准的唯一 owner 方案

- **建议 parent**：`3fb761ae9193e84c7655ababad3c3cfed531a4d0`。本集成任务只读核对了本地精确父链 `0da30679038a9457f1abebc72fbe99f00c8cf3ff` → `7aaa034ab63b82bdf366e5e0e0c9a51e58f73e07` → `3fb761ae9193e84c7655ababad3c3cfed531a4d0`；核对时 HEAD 与本地 origin tracking ref 一致，本轮未查询远端。
- **隔离位置（已批准）**：branch `codync/native-work-projection-u4a2-20261208`；worktree `/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/worktrees/native-work-projection-u4a2-20261208`。owner 状态按主会话通知为实施中；集成者不检查/访问该路径，不自行推断其当前 clean 状态。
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

- **状态**：进行中；Library 主 UI/Artifact 读取、分块校验、rename/reply 等已部分接线；静态 sandbox 和部分离线 fixture 有证据，系统文件保存 adapter、未加载正文能力及完整 HTML 安全边界仍缺。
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

- **状态**：大部分未开始或明确 gap；少量 direct settings/speech/recognition/URL capabilities 存在，不能外推为完整平台能力。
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

## Native / TSX 双 owner 执行规约

1. **Native owner**（当前协调线程 `e5edd147-6819-4388-bfcd-748106e69d6c`）：独占 `nshm/**` 与 `nsh-client/ext/codync-native/**` 的新实现、测试和冻结交付；对新增 list projection 仅交精确字段、缺失/截断语义、时序、预算、错误与 test source。集成者不读写其活动工作树来拷实现，不并发改 owner 目录。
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

### 节点状态

| 子节点 | 状态与实际产出 | 证据 / 下一动作 |
| --- | --- | --- |
| 计划追踪基线 | 已提交并推送 `aa07388`；仅计划文件 | 基于 `95b99b7`，未带入 Remote 审计目录 |
| U0a 当前集成摘要 | 静态修订完成；原失败日志和历史验收保留 | `nsh-tsx-status.md` 当前表；核 `reads.rs` main/thread 分派、Store scope、Conversation page 消费、lead 投影和 queue action 分派；不产生运行通过结论 |
| U0b 全文件/路由映射 | 进行中，未宣称 inventory 已验收 | 增量映射已纳入 U4a.1：official `ThreadsPage.tsx`/`shared/work.ts` 对照 TSX `ThreadList.tsx`/`thread-list.ts`/`preferences.ts`；全量 renderer 文件和路由交叉核验仍未完成，保留原 inventory checkbox |
| U0b Memory 源码职责映射 | 本轮窄范围静态映射完成，全量节点仍进行中 | 见本节五项原文件对应关系；确认官方文件内容为只读，设置写入不等于笔记编辑；无代码扩展、测试或视觉结论 |
| U2b 并行线程能力门控 | 本轮实现完成，静态审查后提交 | 官方 BotEditor 仅在 saved.maxThreads 可用时显示；TSX 使用同 ID 的当前 `botConfig()` 字段存在性区分缺省（不支持）与 null（Unlimited），新 Bot/不支持 Host 不显示控件。沿现有 draft/updateBot，无 native 扩展；熔断测试/build/UI 未运行 |
| U1a 启动/选择/恢复源码复核 | 本次只读复核完成；完整运行验收阻塞 | `App.tsx` 建立 Session/Store 而不自动 connect；`store.ts` 保留 fault、selection/readiness、explicit connect/refresh 路径；未发现本轮可据此独立修正的新缺陷。当前生成绑定/build/Host/截图门禁未变，转入 U2 的独立源码遗漏 |
| U4a 分组投影与 TSX 接线 | native 阶段实施中，集成/TSX 待冻结交付 | 固定 parent 与权限已批准；U4a.3/4 尚未开始，不使用 `bbac8b4` 强套补丁 |
| U2a Bot 用量保护设置 | 已接线待验收；入口提交 `ecd5c96` 已推送 | `BotEditor.tsx` 对已保存且当前投影 `slowNearLimit` 为 boolean 的 Bot 显示原版开关与说明；静态续审将能力门控绑定 `client.botConfig()` 的当前相同 ID，不使用打开编辑器时的旧快照。复用 draft 与既有 `updateBot` 提交，未新增 native 协议。类型/构建/Host/UI/截图和既有测试均未运行；真实保存行为待合法验收 |
| U4a.1 官方语义/TSX 兼容矩阵 | 静态审查完成；仅计划更新 | 基于当前 HEAD `e16314296b0963203a33c55162493a4f0cae0a82`、official `shared/work.ts` 与 `ThreadsPage.tsx`、owner `CONTRACT-REVIEW` 输入；见 U4a 字段矩阵。未改 TSX/native 实现，未运行验证 |
| U4a.2 native 分组/排序投影 | 已批准，native owner 实施中；集成树未改 native | approval `07468e7c-5825-42e0-a450-2d7f20c6671b`；父 SHA 固定 `3fb761ae9193e84c7655ababad3c3cfed531a4d0`，已约定隔离 worktree/branch 与三文件权限。等主会话转交最终冻结包；不查询/轮询、不接触旧树 18 个脏路径 |

## 当前下一步顺序

1. U0a 已收束当前状态冲突；U0b 仍按官方 renderer 文件与现有路由逐步交叉核验，已完成的 U4a.1 映射不得重复；全量 inventory 未审部分保留原状态。U2a 源码入口已接线，需在合法验证条件改变后验收。
2. U4a.2 已获批准，native owner 实施中；不接触其 worktree、不查询进度。最终包到达后按 U4a.3 精确审入，再按 U4a.4 接 TSX；当前保留 `bot/none` + status/created 与已有 filter，不声称 folder/computer/active parity。
3. 当前完成 U2b 这个不依赖 U4a.2 的官方 Bot 设置门控；随后在 U0b 选择未审过的源文件继续静态映射，不重查 U4a.1/Memory。若发现只依赖受限 native seam 的功能，标明依赖，不提前改实现。
4. 仅在协调者提供新且非等价的验收条件后，逐阶段重评 U1…U11 的运行验证；不是本计划的默认立即动作。

本计划记录工作分解，不声称任何阶段通过、全项目完成或百分比覆盖率。

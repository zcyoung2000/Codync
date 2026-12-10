# Codync NSH 桌面端完整迁移计划与验收清单

> **2026-12-07 Memory/Library 源码增量：**Memory 的 `sharedMemory` 与 Host 明确提供的 `harnessMemory` 开关、null/shared 能力显示和 Harness/Dreams 说明已接入；Bot 设置保存不再把 null 编码成 false。Library 的主聊天 Artifact 卡、当前产物安全源码预览、发布/更新事件投影及有界图片附件预览已接入。两项仍未编译、未运行新增测试、未做 Host/UI/截图验收或重打包，不能写成已可用。Memory 文件直接 CRUD/pin/restore 与 Artifact 版本恢复均无已证实的桌面 Host API。

> **2026-12-07 Routine/Memory 集中源码收口（未验证/未打包）：**Routine 创建表单含触发器 JSON、超时、Host 能力门控的目录字段及防重复/Unknown保稿；已有 Routine 编辑覆盖 Host 支持的触发器、IANA 时区、状态、超时与 folder；运行面板呈现 Host 列表最多 200 条身份绑定记录，重试仅针对确切可重试 runId。重试前将 Bot/run 锁写入本地偏好；NotSent/Rejected/Succeeded 请求终态可清锁，Unknown 跨重启保留，解除需显式确认且不会自动重发。Webhook 读取/轮换互斥且页面会话隔离。Memory 本机 loopback 读取拒绝重定向、解析前流式 16 MiB 上限并保留请求身份。Agent/loginProfile 提交复核当前 Host 能力与登录目录。新用例未运行；此前编译三次失败导致等价编译/测试/打包仍冻结，所有当前新增项不能称可用或已验收。

> **2026-12-06 用户最新优先级：先完成功能点，再打磨细节。**执行顺序改为「盘清真实缺口 → 核心功能补齐与必须的可用性验收 → 其余既有功能清单 → 非阻断性美化/精修/性能优化」。本节覆盖旧的“先 UI 后功能”和“账号/远程一律 P0”安排；没有删除完整迁移范围，也不把所有外围功能都插到本机聊天前。近期交付目标是 **2026-12-07 可用版本**，必须区分功能实现、结构化通过、真实 Host/模型通过、最新包原生操作及截图视觉通过，不以包存在或旧测试抵扣。

> 基线快照：官方仓库 `leepokai/Codync`，`main` commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`（2026-12-01，desktop `2.56.0`）；NSH 最新稳定版 `0.8.0`。官方 Electron 快照保存在 `official-electron/`，NSH 应用独立位于 `nsh-client/`。不得删除或改写官方实现。NSH CLI 版本以实际安装的 `nsh --version` 和稳定频道为准。

> [`nsh-ui-parity.md`](nsh-ui-parity.md)继续记录 UI 与可访问性证据，但不再是功能开发前置阶段。错误反馈、准确目标、防重复提交、可操作入口、遮挡/裁切导致不能使用等属于功能或可用性阻断；不是可以后置的美化。颜色、图标精修、像素一致、非阻断间距/动画及没有实证瓶颈的优化后置。所有新 UI 仍须结构化与真实截图模型视觉两层验收；不能因优先功能而删掉验收门槛。

## 当前功能缺口与执行队列（2026-12-06 重排）

盘点基准是指定 [detached 集成树](/Users/Henry/code/Codync/.nsh/worktrees/message-files-joint-20261206) 与最新 [逐元素矩阵](/Users/Henry/code/Codync/.nsh/worktrees/message-files-joint-20261206/docs/nsh-element-matrix.md)，HEAD `e8d854a557babc74d00760ddf9f336c1b9678c96`。已发 [ReadFile RC](</Users/Henry/code/Codync/.nsh/out-readfile-worker-rc-20261206/Codync NSH macOS arm64 ReadFile RC 2026-12-06.zip>)包含该树 worker；主工作区尚未回灌，不把两树状态混称。以下以已有源码与记录重排，没有运行新 Host/UI/模型或把未验项目升格；旧长期表的“未开始/缺模板/缺 rename”等快照不再作为当前实现结论。

### P0：明日基本日常使用的功能与放行门槛

| 功能点 | 当前实现与已有证据 | 真实缺口 / 下一动作 |
|---|---|---|
| 安装、普通桌面启动、连接本机 Host | 新 arm64/macOS 14+ 包、ad-hoc 签名/ZIP 完整性通过；源码支持同用户 Host 发现、认证及错误反馈；本机官方 Host 安装存在 | **最新包未启动/联网，运行与登录状态 unknown。**必须有新成立的安全图形/隔离 Host 条件才继续；旧 UI/截图熔断不重跑，不读取生产 token 补条件 |
| Bot 列表、新建/编辑/取消/删除、常用设置、模板 | 原生入口、逐请求保存回执/草稿会话、模板选择/预览/应用、固定/隐藏及 Unknown 核对均已实现；曾有真实 Runtime→隔离 Host CRUD/重启数据链 | 最新包原生表单/删除确认/模板与错误恢复未实测；permission 在 2.57.2 回读 null 仍未确认，不能冒称权限保存成功；不重做已齐表单 |
| 一对一输入、发送、流式/final、停止、历史恢复 | 公开 Runtime→旧真实隔离 Host 2.57.2→独立确定 ACP 通过；当前有送达 Sent/NotSent/Unknown、nonce 与迟到结果保护 | **最新包原生入口、真实模型成功与重开历史未验。**停止必须对应本次在途回复，不能拿旧 final 认完成；完整日常可用不能仅靠协议证据放行 |
| 草稿跨会话/重启恢复 | 当前 detached 源码已把主聊天/线程草稿扩为文字、附件文件引用与回复引用；Unknown 送达凭据另存于私有回执 Store，显式历史核对而不盲重发 | **修正后的联合行为测试未通过/未重跑，当前最新源码无新包**；真实 App 关闭/重开仍未验。附件路径/引用已实现但不得报验证通过；不可信/丢失附件按错误保稿，已提交正文不恢复为可直接重发草稿 |
| 更早历史、离线/重连、回执丢失 | 分页 header/自动顶部入口、游标/世代、live/tombstone 合并及原生 keyed 锚点已实现；旧真实重连和回执丢失协议通过 | 原生滚动/阅读锚点、最新包断线恢复未验。优先修有实证的数据丢失/错误状态，不再做等价 Runtime 框架或未测性能优化 |
| 用户附件、Agent 共享文件、引用与反应 | 上传/发送有旧真实隔离 Host/ACP 证据；当前源码包含主聊天/线程 `readFile`、引用草稿代次、反应 canonical/fresh-read/Unknown、线程文件卡与校验后系统另存为；readFile worker 24 项旧结构化证据已通过 | **当前源码修正后的行为联合回归未完成，无新包**；系统 picker/clipboard 与文件保存实际 GUI 仍未验。不得把旧 worker/旧包证据当新版本实机通过 |
| 审批、问题卡、needsYou | 允许/拒绝、选项、准确 owner/task/entry 待办切片已实现，审批有旧确定 ACP 协议证据 | 主聊天自由文本回答候选**未合入、Runtime 三次后冻结**；线程卡官方禁止自由输入，并非待加文本框。候选不能借本次计划重跑或混进可用包；新包原生审批仍待验 |
| 队列、线程核心操作 | 一对一排队/撤回/继续、线程创建/切换/续写及附件已有实现与旧真实隔离链；搜索/排序/分组、needsYou、rename/drop 已接线并有结构化测试 | 最新包原生操作与 rename/drop Host 能力实际行为未验；thread/queue 真实目标均已三次，禁止重跑。能力未知保持禁用；不重新实现已经有的按钮 |

**短期放行顺序：**先补会导致丢稿、误发、目标串线或核心入口缺失的确定功能缺口；有新安全条件时并行收口当前安装包的启动→连接→普通聊天→流式/final→历史、对应停止、文件/反应/审批关键入口以及可辨识截图视觉。完成到哪一层就记录哪一层；条件不成立时清楚列阻塞，不伪造“明天已全可用”。功能批次收口再统一构建，不为计划、纯文档或每个小点反复出包。

### P1：仍需完成的功能清单（不提前美化，也不漏掉范围）

| 功能域 | 尚未齐 / 未真实验收的功能 |
|---|---|
| Bot 与 roster | 高级配置完整结构化编辑、批量配置/删除、memory 文件编辑；拖拽持久排序、多电脑真实来源/分组及创建目标选择未齐。本机 section/折叠/Host 顺序、固定/隐藏、模板已做，不再当作缺功能 |
| 聊天与线程 | 主聊天已实现对当前已加载 user/agent 正文的查找与定位；仍缺未加载历史/跨 Bot 的全文搜索。主/线程 Agent `readFile`、SHA 校验与系统另存为入口、Bot/thread 草稿（含附件路径引用与回复引用）跨重启恢复均有代码，但最新修正源码行为和 App 重开待验；系统 picker/视觉受既有阻断。线程创建的目录/model/options/审批/Host Git project place 已写入源码，但候选三次定向构建均未进入测试，末次静态修正未复验且未进新包；Agent/login profile 选择、PR/diff/工作时间线/Artifact 展示仍未齐。群提及方向键/Escape 有源码但未验，不误列为完全未实现 |
| 本机系统与分发 | 文件 picker、general clipboard、原生拖放、通知、窗口/托盘/单实例/崩溃恢复、自动更新与 Host 安装管理尚有实现或实机缺口；当前 ad-hoc 包未公证。Windows/Linux 安装/启动不能沿用 macOS 证据 |
| 账户与远程电脑 | 已有 OAuth/会话/设备登记、配对、Direct/Relay、远程聊天/文件/审批等不同层接线；真实 OAuth/Keychain、iPhone/Cloud、设备与多电脑日常流程未齐或未实测，不称完全未开始，也不插队替代本机聊天 |
| Extensions / Agents | Agent 登录终端与 setup、完整安装/连接/凭据向导及能力门控仍有缺口；不能读取生产凭据或执行卡片命令凑验收。已配置 Agent 的聊天与首次配置流程分开记录 |
| 详情 / Library / Memory | Memory 读取、共享/Harness 设置与说明有未验证源码；Library 列表、主聊天 Artifact 卡、事件刷新、分块安全源码预览、改标题及图片附件内存预览有未验证源码。完整 HTML 容器、产物专属输入、未加载历史文件读取/系统另存为与 Terminal/Browser 分屏未齐；Memory 文件 CRUD/pin/restore 和 Artifact 版本恢复无官方桌面协议，不能伪列为可实现缺口 |
| Workflows / Routines | Routines 创建/编辑/常用触发器时区超时目录、Webhook 读取轮换及最多200条运行历史/手动重试已有未验证源码；编辑 request-specific 回执已有未验证源码；官方 `routines` 固定只返回最近 200 条且无分页参数；真实 Host 执行待验。Workflows 画布/节点编辑/版本恢复仍缺，保留完整迁移目标但不侵占本机聊天 |
| Network / Usage / Settings | 网络成员规则/角色/恢复码、更多系统偏好与权限规则未齐；Usage 现已有展示/选择排序，不再写成完全未开始。对应真实行为仍逐项验收 |
| Voice / Calls / Screen / Island | 实时语音/听写与音频权限、屏幕查看控制、notch/浮窗等未完整移植，列为功能开发，不拿静态 UI 占位算完成 |

### 当前完整功能状态汇总（2026-12-07，按源码实现与验收分列）

此表覆盖下方官方功能 ID 的当前状态，不将历史隔离测试、新包存在或单测通过混作最新源码实机验收。`源码已接入` 仅指代码存在；`旧证据` 指较早源码/独立分层结果；本次三次编译熔断后的组合源码均标记 `未验证`。完整迁移仍未完成。

| 功能 ID / 范围 | 源码状态 | 当前验收与剩余功能 |
|---|---|---|
| WIN-01 窗口与生命周期 | macOS arm64 开发包、基础窗口已实现 | 最新组合未启动；单实例、托盘关闭/恢复、多屏、崩溃恢复、跨平台未验 |
| WIN-02 Host 生命周期 | 连接发现、健康/认证错误反馈及有限启动接线 | 安装/卸载/版本迁移/服务管理不完整；最新包未联网 |
| NAV-01 导航 | 核心 Bots/Threads/Workflows/Computers/Network/Extensions/Usage/Settings 路由已接入 | 原生通知/升级/托盘摘要和全局入口仍不完整；最新组合未验 |
| BOT-01 Bot roster | 列表、状态、固定/隐藏、搜索、section 分组/折叠与 Host 活动排序已接入 | 多电脑分组、拖拽持久排序未实现；最新组合结构化回归被编译熔断阻断 |
| BOT-02 Bot 创建/设置/模板 | 基础 CRUD、编辑/取消、模板选择/导入导出及常用设置已接入 | 批量操作、memory、完整高级结构仍缺；新线程目录/model/options/审批/place/Agent/loginProfile 均有候选源码，累计三次编译失败、0 行为用例运行 |
| BOT-03 Memory | 详情层/文件/来源/额度/版本、本机 `memory`/`memoryFile` 有界读取，以及共享/Harness 设置能力门控与说明已接入源码 | 本轮设置用例未执行；Host 设置、原生操作和截图未验。官方桌面无文件 CRUD/pin/restore；Agent turn 内的 memory 工具不能冒充桌面 API |
| CHAT-01 消息/历史 | 主聊天发送/SSE、历史分页、查找已加载内容、停止、引用、反应及加载更早入口有源码 | 跨 Bot/未加载历史全文搜索和最新组合行为回归未完成；滚动锚点/原生交互未验 |
| CHAT-02 Composer/附件/队列 | 文本、多行、上传/发送、队列撤回、Bot/thread 草稿（含附件引用与回复引用）持久化有源码 | 系统 picker、paste/general clipboard、drag/drop 仍受阻；最新组合行为与重启验收未通过/未重跑 |
| CHAT-03 Entry/审批/Markdown | 常见消息、Trace、审批选项、decision 与确认保护已接入 | 完整 Entry/Markdown/Artifact 展示仍部分缺失；主聊天自由文本回答候选因 Runtime 三次尝试冻结且未合入；最新原生审批未验 |
| CHAT-04 线程详情 | 详情、续写、附件、停止/重试、needsYou 精确卡片、rename/drop 已接入 | PR/diff/工作时间线等未齐；真实 thread 目标已熔断，最新原生线程操作未验 |
| THREAD-01 Threads | 搜索/排序/分组、创建/切换、常规目录及 Agent/loginProfile 线程选择有源码 | 新增 Agent/loginProfile 选择尚未编译/行为验收，线程设置累计三次失败已熔断；多电脑筛选、Host/UI/视觉未验 |
| WORK-01 Workflows | 列表、新建、运行/启停/删除、历史和步骤等部分接入 | 完整画布/版本/交互与端到端恢复不齐 |
| EXT-01 Agents/Extensions | 目录、部分 connectors/skills 与页面接线 | 安装/卸载、Agent setup/login terminal、完整凭据/连接向导未齐；真实 OAuth 不验 |
| ROUT-01 Routines | 列表、创建/编辑草稿、启停/运行/删除接入；创建/编辑支持 Host 多触发器、IANA 时区、超时、状态与能力门控 folder；展示 Host 当前最多 200 条的运行详情，重试前复核指定失败 `runId`；Webhook 读取/轮换专用互斥和未知保护有源码；编辑保存已接逐请求回执和 Bot/Routine 响应身份核对 | 官方 `routines` 无 200 条以外分页协议；Webhook Host 实际操作/视觉及编辑逐请求新增源码均未编译或行为验收；本轮未打包 |
| LIB-01 Library/Artifacts | Library 列表/分类、主聊天结构化 Artifact 卡、发布/更新有界事件投影、`readArtifact` 分块/hash/安全 HTML 源码预览、`renameArtifact`、共享文件预览及本机 `readUpload` 图片预览已接线 | 新增 13 个 Library 用例及组合源码未运行；HTML 交互查看、产物专属输入/草稿、未加载历史文件读取和系统另存为仍缺；Host/UI/视觉未验。官方无 Artifact 历史恢复、删除、置顶或公开分享端点 |
| SETTINGS-01 General/Account | 本地常用偏好、部分账户/回调接线 | 真实 OAuth/Keychain、账户删除及系统偏好未验/不完整 |
| SETTINGS-02 Computers/Network/Access | 配对、设备、Cloud/Relay 和网络部分接线 | 真实手机/Cloud、访问规则、恢复码及生产账户流程未验/不完整 |
| SETTINGS-03 Voice/Calls | 无完整可用功能面 | 语音设置、音频、通话与听写未实现 |
| SETTINGS-04 Usage | Host Usage 展示及本地排序/显示控制 | 真实账户配额刷新与最新包状态未验 |
| SETTINGS-05 Updates/reset | 有限 Host 状态读取 | NSH 更新器、完整 Host 更新/重置数据流程未实现 |
| SCREEN-01 Screen/Computer Use | 页面路由/状态占位有限 | 实时屏幕查看、输入授权与恢复未实现 |
| ISLAND-01 Island/notch | 未实现 | 独立浮窗、快捷操作与动画未实现 |
| TRAY-01 Tray/通知 | 未实现 | 系统托盘、原生通知及 Bot/审批摘要未实现 |
| SYS-01 系统集成 | 文件读取/另存为、部分安全账户/远程通道有源码 | 原生 picker、clipboard、拖放、通知、开机启动、SSH/语音/屏幕/更新等仍缺或受熔断未验 |
| SYS-02 设计/可访问性/本地化 | 部分原生控件有可访问状态/标签 | 全量键盘/VoiceOver、RTL/字体/主题视觉和官方同状态截图未验 |
| DATA-01 协议/状态恢复 | Host HTTP/SSE、请求身份、分页/nonce/Unknown 保护等有源码及旧分层证据 | 当前组合源码的最后行为回归未通过/未重跑，不能把旧证据升级到本包 |
| DIST-01 分发 | macOS arm64 ad-hoc 开发包曾成功构建 | 本次候选没有新包；无公证/安装器/自动升级，Windows/Linux 未实测 |

### P2：功能收口后再做

非阻断的像素对齐、配色/头像/图标、动画、间距精修、未发现实际瓶颈的性能/架构优化与相似度评分后置。影响可读、误操作、控件不可达或长内容被遮挡的缺陷仍按 P0/P1 功能问题处理。保留全部安全边界、用户移除顶栏/前后退的要求、全局熔断和不 commit/push；不把功能优先解释为取消结构化或真实视觉验收。

## 验收标准（完成定义）

本项目的终态是**完整软件迁移**，不是 MVP、原型或短期垂直切片。只有在以下条件全部满足时才可宣告完成：

- [ ] 对照当前官方桌面端逐屏、逐主要交互和主进程职责完成可追溯的功能清单；所有行均移植、回归通过，或有经用户同意的明确差异。不能把“已有另一个桌面客户端”算作 NSH 实现。
- [ ] NSH 桌面端能独立安装/打包，使用官方 Rust Host 与兼容的官方 wire 协议，不另造一份 bot/agent 业务逻辑；没有“待实现”“占位”“仅展示”功能。
- [ ] 正常用户流程在本机打包应用中端到端验证；完成 Host 生命周期、安全授权、本机账户/远程电脑、断线恢复、发送/流式/附件、设置/系统集成等对应的验收测试。
- [ ] `cargo fmt --check`、Clippy（如适用）、单元与集成测试、NSH 测试、NSH release package、安装启动验证全部通过。macOS、Linux、Windows 平台支持分别实测或把机器/SDK 阻塞明示为未通过，不能声称已验收。
- [ ] 无秘密进入源码/日志；Host 令牌保存在系统安全存储或受限权限文件；外部链接、文件、账户回调等遵循最小权限。
- [ ] 只有全清单完结且证据记录齐全后，才可把迁移标为完成。短期演示可作为阶段产物，不能替代上述定义。

## 现场盘点与规模

- [x] 目标目录最初为空且没有 Git 工作树；未发现并覆盖用户已有改动。
- [x] 抓取官方当前 `main` shallow snapshot 至 `official-electron/`（快照仓库本身仍为独立 Git 仓库，干净，`main` 2.56.0）。该目录只读参考，不修改、不删除。
- [x] Electron renderer 有 363 个 `views/` 文件（185 个 TSX 页面/组件）；桌面主进程 `src/main/` 根级有 39 个模块、channel 另有 5 个。完整计数覆盖情况见逐文件索引。主进程包括 Host service/proxy、tray/menu、账户与云、加密 channel、SSH、screen、speech、notch island、updates、notifications、文件桥、崩溃恢复等。
- [x] 安装官方当前 NSH 稳定版 `0.8.0`；NSH CLI 原生 Rust 项目初始化于 `nsh-client/`。
- [x] Host API 基线以 `official-electron/host/src/api/`、`host/src/api/http.rs` 为准：本地 loopback `GET /health`、带 Bearer token 的 `POST /api/{method}`、catch-up + live `GET /events?since={rev}&client=desktop` SSE。token 默认从 `~/.codync/token` 读取；不改协议，不触碰 Host 的业务职责。
- [x] 完整逐文件核对索引已建立：[`nsh-migration-inventory.md`](nsh-migration-inventory.md) 覆盖官方全部 renderer 页面/组件文件、设计系统、stores、shared models、主进程、channel、preload、helper 和桌面构建配置。尚无任何迁移功能通过完整验收。
- [x] `nshm/` 独立 Rust crate `codync-nshm`：集中管理 loopback Host API/SSE、Bot/history/send wire 对接，不挪用 React/Electron 组件。

## 官方 Electron 桌面代码规模（实测，不是新实现 LOC 目标）

统计基线为官方远端 `main` 当前指向的 commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`（desktop `2.56.0`）。使用 Git 跟踪文件统计 `apps/desktop/`；物理行数包含空行和注释，非空行仍包含注释。排除 `package-lock.json`、`node_modules`、vendor、生成/构建目录、未跟踪文件和 `host/` 下的 Rust `codync-host`。桌面目录共 892 个跟踪文件：1 个 lockfile 不计行数，9 个 PNG 作为二进制资源单列，其余 882 个文本文件计数。SVG 虽是文本，单列为资源而非逻辑代码。

| 范围 | 文本文件数 | 原始物理行 | 非空行 | 统计说明 |
|---|---:|---:|---:|---|
| Electron main + preload | 44 | 5,100 | 4,650 | main 实现 42 个 TS 文件（根级 39 个 + channel 实现 3 个）及 preload 2 个文件；channel 的 2 个测试单列在测试项 |
| React renderer（UI、stores、libs） | 384 | 42,161 | 39,237 | 不含单列的 CSS、测试、shared、Host client 和资源 |
| Shared IPC/API contracts + domain | 47 | 4,822 | 4,333 | `src/shared/ipc.ts` 单文件 355 行（336 非空）；其余含模型、兼容和领域 helper |
| Host API client | 1 | 356 | 323 | 官方 renderer 的 `host-client.ts`；迁移采用独立 Rust adapter，不照搬 TS 实现 |
| Unit/E2E tests 与测试支撑 | 260 | 20,301 | 18,482 | 含 106 个 `e2e/` 文件和其余单测/fixture |
| CSS 样式 | 62 | 8,975 | 8,672 | NSH 不读取这些 CSS，设计/交互需转成原生 layout/style |
| SVG/vector 资源文本 | 50 | 623 | 622 | 资源文件，不按业务 LOC 估算；9 个 PNG 共 113,687 bytes 另计 |
| Native helpers | 2 | 180 | 160 | macOS speech Swift helper；不含 Rust Host |
| Build/tool scripts | 18 | 1,013 | 947 | 测试脚本已放入测试项 |
| Build/config/other text | 14 | 616 | 606 | 包含桌面构建与 lint/typecheck 等配置，不含锁文件 |

以上类别合计 **84,147 行文本（78,032 非空行）**，其中包含测试、样式、SVG 和构建配置，不能都视为需要翻译的产品逻辑。剔除测试、CSS、资源文本及构建配置后，产品/平台相关实现约 **52,619 行物理行（48,703 非空行）**；若把构建工具脚本也算上，则约 **53,632 行（49,650 非空）**。因此对“完整 Electron 前端有多大”的口径化回答是：**约 8.4 万原始文本行全范围；约 4.9–5.4 万非空产品/平台实现行，另有约 2.0 万测试行、0.9 万 CSS 行和独立资源。**

复算命令：`python3 tools/count_official_desktop_loc.py official-electron`。该脚本只读 Git 跟踪文件，文件范围和排除项与本表一致；官方 Host/Rust 不在统计输入中。

### 可复用内容与需要重新实现的工作

- **尽量原样保留的功能边界：** Rust `codync-host` 及其 agent/bot 执行逻辑不在迁移范围内；桌面端继续走官方 HTTP/SSE/relay 协议，从根本上避免重写后端业务。wire 字段、事件语义、兼容规则和测试场景可作为 Rust DTO、适配器与回归测试的规格。
- **可复用为设计/验收资料，而非直接粘贴代码：** 官方流程状态、表单校验规则、host-client API 行为、错误语义、E2E 用例、布局尺寸/颜色/文案。50 个 SVG 和 9 个 PNG 在许可和平台适配允许时可复用为素材。
- **必须重写/移植：** 42,161 行 React renderer 中的 JSX、hooks、store/UI 生命周期与 CSS 样式；5,100 行 Electron main/preload 的 IPC、窗口/托盘、SSH、账号、安全存储、更新、通知及 OS 集成；JS/TS shared DTO/helper 需要转为 Rust 类型和逻辑，并对 NSH native API 做权限、安全及平台行为验证。
- **不要按行数推导复用百分比：** NSH 是 Rust 原生组件/layout 模型，不是 React JSX 渲染器；因此 React/Electron 源码的直接可编译复用基本没有。可复用的是行为、wire 约定、文案和部分图片，而不是将 TS 文件逐行翻译。保持 Host 原样属于“继续使用既有服务”，不等于复用了 Electron renderer 代码。

按当前 scope 先给一个**低置信、仅供资源规划**的输出量级：新 NSH/Rust runtime 源码约 **4–7 万非空行**，迁移后的测试约 **1.5–2.5 万非空行**；布局 DSL、Rust 类型表达、平台 wrapper、测试策略均可能令真实结果超出范围。此数字不是新代码验收条件，也不是工期换算公式。先完成核心聊天/Bot 和一个平台的对照切片后再基于实测重估。

## 完整功能对照矩阵

状态：`未开始` / `进行中` / `已移植待验证` / `已验收` / `阻塞`。矩阵中的 `[ ]` 必须逐项勾选；计划文档与代码一起更新。

| ID | 官方页面/职责 | 必须覆盖的功能与状态/验收条件 | 风险/依赖 | NSH 状态 |
|---|---|---|---|---|
| WIN-01 | 应用启动、主窗口、窗口生命周期、崩溃恢复 | 多显示器/窗口尺寸/前置激活/关闭到托盘/重开/崩溃恢复/单实例/深链回调；退出与 Host 清理安全 | NSH Desktop/平台事件、OS 行为 | 未开始 |
| WIN-02 | `HostStateView`、`host-controller`、`host-proxy` | 缺少 binary、未安装、启动、运行、失败；安装/启动/重启/停止/卸载、host fingerprint/version、日志路径；健康检查与 token 校验；连接错误呈现 | `codync-host` 安装包路径、服务权限、launchd/systemd/Windows service | 进行中（基础 API） |
| NAV-01 | `NavRail`、`ChatWindow` | Bots、Threads、Workflows（host 支持时）、Computers、Network、Extensions、Usage、Settings；通知点/审批数/账户头像/升级提示/导航恢复/快捷键/搜索 | 全局 app model + stores | 未开始 |
| BOT-01 | `BotRoster`、`BotRow`、`BotStore` | 多 Bot 列表、状态/活动/未读与待审批、分组/排序/置顶/隐藏、拖动/筛选/电脑分组、章节/徽标/图标、空/加载/离线态 | Host SSE、缓存、roster layout/drag/drop | 进行中（基础 roster） |
| BOT-02 | 新 Bot、编辑 Bot、Bot 模板、导入 Bot | 新建/组/模板/导入预览与冲突、工作目录/项目/分支/worktree、model/options/effort/fast mode/permission、fallback、login profile、connectors/skills、custom icon、批量配置/删除 | 表单、folder picker、Host API、文件导入 | 进行中（基础创建/删除、当前 Bot 常用设置字段编辑已接入；尚无完整结构化高级配置、模板、分组和导入） |
| BOT-03 | Bot memory、memory files/info | memory 层/规则/文件、读写、共享与 harness memory、摘要与来源/额度/错误；遵循 Host 权限 | Host memory API、文件安全 | 未开始 |
| CHAT-01 | `ChatView`、`ThreadChat`、`ChatLog`、`ChatRows` | 会话选择/历史分页/滚动位置/查找/滚动定位/只读历史、重试/停止/继续/回复引用、反应、消息状态、键盘可达/无障碍 | 185 TSX 迁移不等于 UI 照搬；模型与虚拟列表 | 进行中（基础聊天历史、较早分页、发送与 SSE 增量已接通；滚动定位/搜索/完整消息状态等仍未完成） |
| CHAT-02 | `Composer*`、attachments、queued messages | 草稿持久化（每 bot/电脑）、发送/多行/快捷键/队列/取消/重试、上传与粘贴图/文件、回复引用/选区、drag/drop、图片/文件下载、剪贴板、附件安全 | native file dialog、分块 Host upload、token 安全 | 进行中（文本发送、附件分块上传/发送、发送结果状态基础实现；粘贴/拖放/下载/草稿持久化及完整队列交互未完成） |
| CHAT-03 | Markdown、trace、permission/decision/handoff/routine notices | Markdown/代码块/表格/链接/图片/Artifacts；思考/工具/计划/事件详情；授权审批允许/拒绝；decision 多选/推荐；handoff/通知/流程消息；流式增量更新/旧主机兼容 | 全部 Host EntryData 联合类型及 renderer parsing | 进行中（按官方聊天可见性规则过滤内部条目；权限/decision 卡片和回应动作已有基础实现；完整 Markdown、Trace、handoff 及审批端到端覆盖未验收） |
| CHAT-04 | 侧栏详情、工作线程、工作时间线 | bot/线程工作卡、排队、上下文/预算、状态、线程 transcript/PR/文件 diff、模型切换、start/rename/stop/retry/drop/continue、旧线程分页与保留时间 | 工作任务复杂状态机 | 进行中（新建线程、taskId→threadId 解析、当前 transcript、线程 SSE Entry 过滤/更新、线程发送/附件、停止/重试基础控件已接入并经隔离 Host UI E2E；rename/drop/旧线程分页/失败状态及完整工作流交互未完成） |
| THREAD-01 | Threads page、thread detail/start | 跨 Bot/电脑线程筛选/分组/排序/搜索/新建线程/文件/文件夹/agent/model/login/place/worktree 配置/历史/详情 | 多电脑数据和工作线程资源 | 进行中（线程列表/创建入口/详情/发送及常规筛选接入；本轮增加 Bot 绑定的 Agent/loginProfile setup 投影，但候选代码未编译/验收；多电脑筛选、分页与 PR/diff 详情未完成） |
| WORK-01 | Workflows canvas/editor/list | 工作流图画布/节点/边/连接/验证/Undo redo/剪贴板/缩放/小地图/pin/快捷键/字段/聊天辅助/运行记录/step、启停/删除/实时同步/错误 | 33 个 TSX 源文件；Host workflows API；复杂画布手势 | 进行中（NSH 原生列表、新建空白、启停/运行/删除；canvas、编辑器、runs/steps 尚未迁移） |
| EXT-01 | Extensions marketplace | Agents/catalog/marketplace、安装/卸载/来源/连接向导、Composio connectors/凭证/登录配置、API keys、agent setup/login terminal、skills、授权设备/MCP、错误/重试 | 27 个 TSX、凭证永不离开 Host vault、浏览器 OAuth | 未开始 |
| ROUT-01 | Routines | 列表/新建编辑、触发器/时间区/日程、Webhook 凭据轮换、运行状态/失败重试/删除/启停、Host live changes | 定时和时区、webhook 安全、9 个 TSX | 进行中（当前源码已有触发器/timeZone/folder 创建表单、完整 Host 支持字段编辑、最多 200 条运行历史详情及 retryable run 操作、Webhook/Event 凭据读取与轮换；均待解除验证熔断后集中编译与行为验收；200条分页与实时回执恢复仍缺） |
| LIB-01 | Library/Artifacts | artifact 列表/分类/安全文本预览/标题编辑/版本/hash/分段读取/文件导出/协议 scheme/外部链接 | 安全 HTML 隔离、5 个 TSX | 进行中（列表、分段读取/hash、限制文本预览、标题编辑、共享文件预览/来源元数据有源码；由独立 LocalHost 与精确方法 allowlist 实现；版本历史/恢复、系统另存为及详情集成未齐；12 用例未运行） |
| SETTINGS-01 | General settings | 账户登录/登出/删除、主题/系统外观、语言、文字大小、图标/思考显示、Dock/开机启动/通知、岛/快捷键、隐私分析、隐藏 Bots、支持链接 | app settings persistence, Clerk | 进行中（账户登录/回调、登出与设备登记已接 `RemoteRuntime`；真实 OAuth callback/Keychain 验收、删除账户及其余设置未完成） |
| SETTINGS-02 | Computers/Network/Access | 本机/远程设备、电脑连接/睡眠/唤醒/电脑切换/设备许可与撤销、配对/审批/二维码、网络/邀请/成员/角色/云助手、权限规则与安全说明 | 账户/cloud/relay/channel/X25519, no leaking secrets | 进行中（Host 配对 offer/二维码、审批/拒绝/撤销、Cloud 控制、账户电脑固定公钥校验、账户电脑 Relay channel 与 handshake events 已由 NSH runtime 接线；`nshm` 协议测试覆盖 Direct/Relay；NSH UI 的出站 Direct 电脑连接、聊天同步，真实 iPhone/Cloud/断线 E2E 未验收） |
| SETTINGS-03 | Voice settings、Calls、Dictation | 语音通话、实时 OpenAI/Gemini/Cloud/on-device engines、录音/播放/搜索结果、会话重连/质量、转写、语音快捷键、平台音频授权 | microphone/audio native modules; macOS speech helper; 18 call source files | 未开始 |
| SETTINGS-04 | Usage | provider/service limits、bars/resets/login profiles、展示选择/排序/隐藏、托盘摘要/图标样式、刷新/错误 | 读取 Host usage，只展示不使用 agent credentials 直接调用服务 | 未开始 |
| SETTINGS-05 | Updates/reset | NSH app 与 Host 自动/手动更新、进度/可用/失败/重启前结束 Host；全量 reset、设备撤销、账户 signout、保留数据策略 | NSH updater/package与 host update独立 | 未开始 |
| SCREEN-01 | Screen viewer / Computer Use | WebRTC 屏幕、显示器选择、缩放/触控输入、权限/暂停/断开/自动恢复、安全授权 | Host、screen helper、WebRTC/Ice/硬件权限 | 未开始 |
| ISLAND-01 | Notch island (macOS)/浮动入口 | notch 尺寸/窗口层级/点击穿透/动画/摘要/审批/快捷语音/消息输入/状态；跨屏幕/全屏正确 | 依赖 macOS 专属 NSH native window APIs，风险高 | 未开始 |
| TRAY-01 | Tray/system menu | 状态/配对/打开窗口/最近 bot/停止/审批/Usage/Network/屏幕/更新/字体大小/语言/图标/键盘导航；Windows/Linux 系统托盘差异 | NSH tray/system menu capability 必须实证 | 未开始 |
| SYS-01 | Main/preload IPC: files/auth/ssh/cloud/speech/notifications | 替代 355 行 `window.codync` bridge 的安全 native modules：OAuth scheme/回调、Cloud signed API/account sessions、encrypted channel & presence、SSH config/process/tunnel、screen helper、speech、文件 picker/save/clipboard/drop、通知、错误报告、analytics、appearance、launch-at-login、tray summary | 39 个 main 根级模块 + 5 个 channel 模块及敏感系统 API；需要正式 nshm/API 与 capability audit | 进行中（账户/Cloud/Host pairing/Direct-Relay channel/secret-store 层已实现并接入 `RemoteRuntime`，有隔离安全测试；真实 OAuth、设备和 Cloud E2E 未验收；其余系统 API 未迁移） |
| SYS-02 | Assets/design/accessibility/l10n | 图标/SF symbols/Agent/provider logos/custom icons、头像/动画、色彩/明暗主题/系统字体、每个语言及 RTL?、动态文字缩放、键盘与 VoiceOver/读屏、reduce motion、focus/模态栈 | 14 个组件文件，资源许可与跨平台 glyph map | 未开始 |
| DATA-01 | Models/compatibility/local caches | 严格 camelCase wire models、old-host upgrades、rev/catch-up/snapshot/mirror/cache/paging、optimistic rollback、clientNonce、schema mismatch refetch、reconnect grace/backoff/resync、multi-computer scoped IDs | 不要把 Electron/React store 搬过来；Rust typed domain and tests | 进行中（自定义基础 DTO） |
| DIST-01 | Packaging, installer, updates, diagnostics | macOS `.app`/签名/notarize/permissions；Linux deb/rpm/AppImage/service；Windows installer/service；bundled/installed Host selection；updater/release channels；卸载与数据保留 | NSH package target 需逐平台验证；Host installers独立 | 未开始 |

## 官方桌面端清单基准（逐目录）

官方 renderer 页面目录：

- `apps/desktop/src/renderer/views/` 根：`AccountWelcomeView`、`BotRoster`/`BotRow`、`ChatWindow`、`NavRail`、`ThreadsPage`、`SearchPalette`、`FindBar`、`PairingWindow`/`PairingCode`、`HostStateView`、`StartupRecovery`、computer roster/filter/badge、更新/通知/对话框/菜单/引导/账户/邀请等。
- `bots/`：Bot/Group 创建编辑、模板/导入、Agent 模型和 effort/fallback/compaction/approval 设置、项目/worktree、custom icon、folder picker、memory/login/network 等（33 个文件）。
- `chat/`：composer/附件/队列/拖放、长对话及 Markdown、权限与 decision、trace/计划/工具、工作线程/时间线/文件/PR、Terminal/Browser/DevServers/Details/voice/input 等（112 个文件）。
- 其他完整域：`call/`（18）、`computer-access/`（7）、`island/`（8）、`library/`（5）、`marketplace/`（27）、`routines/`（9）、`screen/`（6）、`settings/`（34）、`usage/`（5）、`workflows/`（33）。逐文件索引附在本计划末尾。

官方 `apps/desktop/src/main/` 根级有 39 个 `.ts` 文件，另有 `channel/` 下 5 个文件。完整 renderer、main、preload、原生 speech helper、tools、build config 逐文件见 [`nsh-migration-inventory.md`](nsh-migration-inventory.md)。

## 实施阶段 / 依赖 / 时间

**历史阶段安排（当前实现/优先级由顶部 2026-12-06 队列和最新逐元素矩阵覆盖）：** `nsh-client/` 曾先接账户会话、OAuth callback、配对、Cloud、固定公钥与 Relay 事件订阅，随后远程聊天/文件等已有后续实现；不再沿用“仅显示事件/尚无远程消息”的早期结论。真实 iPhone/账户/睡眠唤醒 E2E 仍不能由隔离协议或 UI 接线代替，未验收不宣称手机互通，也不自动提升为当前 P0 插队项。

1. **已完成盘点，已建立全功能矩阵**：锁定官方快照；页面、stores、main/preload、Host API、NSH 稳定版与 Rust 构建链。先完成这一步，未发现原工作目录改动。
2. **NSH-host 集成基础（首个垂直切片已实现，继续回归）**：独立 `nshm` Rust crate 使用官方 Host API / typed DTO / loopback Bearer token 约束；Host health 与受管前台子进程启停；SSE catch-up + live、revision 游标、断线重连/补拉；Bot roster、会话历史与较早分页、文本和附件发送、基础线程 transcript；UI 响应状态与权限/decision 基础卡片。workspace 单测、headless shell 和隔离官方 Host smoke 有通过记录。产品级后台 service、密钥链、真实账户/Agent 凭据、附件全链路 UX 和原生窗口人工验收仍未完成。
3. **完整核心交互**：Bot CRUD / settings / groups / projects / templates / import / memory / approvals；对话所有 entry 类型、Markdown、安全 HTML、pagination/search/scroll/attachments/uploads/queued sends/reactions/reply、threads/trace/work cards；virtualized chat 大量历史性能及无障碍回归。
4. **次级页面完整移植**：Threads、Workflows canvas、Extensions/marketplace、Routines、Library/Artifacts、Usage、Computers/Network/Access、Voice/Calls/Screen 等；逐模块测试与官方行为比对。
5. **系统面能力/架构 nshm**：Clerk OAuth callback、账户会话/设备登记、Host 配对/设备管理、Cloud/Relay 和端到端加密通道已接入 `RemoteRuntime` 并有隔离协议/安全测试；NSH UI 已接线，真实身份/移动设备链路未验收。SSH/tunnel、tray/menu、app menu、dock/login item、updates/notifications、speech、screen、notch island、file sinks/clipboard/drag drop、crash recovery、analytics/appearance、single instance/deep links（除 OAuth scheme）仍未迁移。
6. **完整发布与真实用户验收**：三个平台 NSH builds, package, install/launch, update/uninstall/data-preservation；Host 连接、断网/休眠、长对话、附件、语音、Host permissions、登录/远程多电脑；单元/集成/UI E2E/无障碍/安全检查。对照本表逐项收口，再才算最终交付。

工期不能从 LOC 乘一个固定速度得出：这些数字也不代表 NSH 输出文件会有同样行数。仅按一个经验丰富的全职工程师作**低置信、多月级资源规划**，完整跨平台迁移可先按约 3–6+ 个月这个宽区间准备；账号/云/Relay、SSH、安全审查、语音与 screen、tray/notch 和真实设备回归可能拉长时间，团队并行、可用服务凭证与硬件会改变进度。此前任何 6–12 周口头估算都不是承诺，也不能解释为全量验收期；在核心聊天/Bot 迁移切片完成后按实际吞吐重新估算。明天可交付边界仍是阶段产物，不能视作完整成品。

## 当前可执行开发与验证命令

```sh
# Stable NSH version; update only on official stable channel
~/.local/bin/nsh --version
~/.local/bin/nsh update stable

# NSH dev/run on the current macOS native desktop
cd nsh-client
~/.local/bin/nsh run
# or direct native runner
cargo run
# launch the packaged macOS app
open ".nsh/out/Codync NSH.app"

# Checks, tests, packaging
cd nsh-client
~/.local/bin/nsh check
~/.local/bin/nsh test
cd ..
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd nsh-client
~/.local/bin/nsh package --target macos --arch arm64 --out .nsh/out-validation
# optional targets require corresponding toolchains/platform validation
~/.local/bin/nsh package --target linux
~/.local/bin/nsh package --target windows
```

Desktop Host connection configuration: `CODYNC_PORT` (default 19222), `CODYNC_URL` (optional full base URL), `CODYNC_TOKEN` (preferred runtime injection; do not put into shell history/logs) or `CODYNC_TOKEN_FILE` (default `~/.codync/token`), `CODYNC_HOST_BIN` (Host executable). Never commit token. The packaged app needs a proper service-management adapter and installed/bundled Host; a PATH-only command fallback is not production install support.

## 明日可交付边界（不可冒充完整软件）

明天可交付边界仍是**macOS 原生阶段切片，不是完整软件**。本轮新增并接线：账户配置/会话恢复、Apple/Google/GitHub 浏览器登录与 NSH 独立 callback、设备登记/退出、官方 Host 配对 offer/二维码/请求批准或拒绝/设备撤销、Cloud 状态/启停/加入账户前影响预览、账户电脑目录/固定公钥校验、账户电脑 Relay 加密握手及握手 revision 后的事件订阅与类型日志。本机桌面至 Host 的 Bot/聊天历史/发送/SSE 基础功能继续沿用既有切片，前提是用户安装并配置兼容的官方 Host。NSH UI 尚未接出站 Direct 电脑连接、自定义私有 Relay 地址/令牌管理。远程通道掉线后只支持用户显式重新连接；从新握手 revision 订阅其后的事件，不自动重连、不重放请求、不补齐断线期间事件。远程事件仅显示类型并及时 ACK，不传输聊天历史/消息/附件、不执行远程命令。新加入的账户电脑/私有 Relay E2E 使用临时 Host、随机临时身份与本地 Relay；**没有真实账户登录、真实 iPhone 扫码/批准、用户 Cloud、手机远程消息或睡眠/唤醒恢复验收**，也没有人工逐屏视觉确认。演示应使用独立测试账户和隔离 Host，不要使用用户生产凭据。账户配置中的 Cloud API 地址不会被误写入 Host Relay URL。开发预览包 `nsh-client/.nsh/out-closeout-20261203/Codync NSH.app` 已重建并通过 arm64、adhoc 签名结构与 8 秒隔离启动 smoke；包未经公证，不含产品级 Host 安装/后台服务管理，不是正式发布安装器。完整 Bot/聊天细节、全量页面对等、SSH/语音/screen/tray/notch、跨平台构建、签名公证和系统集成都仍按迁移矩阵后续推进；本切片不等于全部 Electron 前端迁移，也不等于手机互通产品。

## 迭代验收记录

| 日期 / 版本 | 清单范围 | 构建 / 测试 / 安装 / UI 验收证据 | 未通过项及原因 | 状态 |
|---|---|---|---|---|
| 2026-12-03 收尾复核 | NSH 配对二维码在过期边界立即隐藏；本机清除二维码需确认且明确不撤销 Host 端凭据；手机直连确认对话框显式处理确认/取消/弹窗失败；Cloud 页面区分 Host 已连接、外部管理、NSH 已启动但未确认就绪 | 严格隔离 `HOME` 与临时 `CODYNC_HOME`，设置 `CODYNC_DISABLE_ACCOUNT_BOOTSTRAP=1`，移除继承的 `CODYNC_*` 用户配置；`cargo fmt --all -- --check` 通过；`cargo check --workspace` 通过；`cargo test --workspace`（31 passed、3 ignored，7 suites）；新增配对过期边界与监听状态单元测试各 1 passed；`cargo clippy --workspace --all-targets -- -D warnings` 无问题；隔离 `nsh check` 通过、headless `nsh test App.test.tsx`（4 passed）及 `nsh test App.test.tsx --target macos`（4 passed，Tokens unsupported 提示为平台忽略功能）；`nsh package --target macos --arch arm64 --out .nsh/out-closeout-20261203` 成功；`codesign --verify --deep --strict` 通过，签名为 ad hoc、无 Team ID，bundle ID `dev.codync.desktop.nsh`、Mach-O arm64；隔离 HOME/CODYNC_HOME、`CODYNC_URL=http://127.0.0.1:1` 下打包 app 存活 8 秒后主动终止 | 不涉及真实 Clerk、Keychain、iPhone、用户 Cloud、真实 Host 重启或人工逐屏视觉验收；配对确认取消分支已按实现检查，但没有对话框手动注入自动化；NSH package 有 1 条非阻塞警告；app 未公证，不是正式安装器；官方 Electron 仅做最终只读 Git 状态核查 | 可运行的 macOS arm64 开发预览；隔离测试通过；全量迁移与真实手机互通未完成 |
| 2026-12-02 初次启动 | NSH 0.8.0、官方快照、全功能矩阵/逐文件索引、独立 `codync-nshm` adapter、本机 Host HTTP/SSE、本机隔离 Host smoke、基础对话 shell | `cargo fmt --all -- --check`、`cargo test --workspace`（8 passed）、`cargo clippy --workspace --all-targets -- -D warnings`、NSH `check`、NSH `test`（2 passed）、macOS `.app` package、`codesign --verify --deep --strict`、打包二进制启动 8 秒存活；隔离 Host smoke（临时 `CODYNC_HOME`/随机 loopback port） | 完整迁移仍未验收；仅 macOS 打包/启动验证；Linux/Windows、签名公证、安装卸载、生产 Host 生命周期及清单的大量功能均未完成 | 进行中 |
| 2026-12-02 增量复核 | 在不改官方快照前提下，`nshm` 官方 Host history API 加载更早页；NSH 路由/非聊天通用 Host 数据面板、按钮端 Bot CRUD 基础入口和本机受管 Host 子进程 lifecycle；文档进一步明确通用数据面板并非功能页移植 | `nsh update stable` → `nsh 0.8.0` 为 stable 最新；`cargo fmt --all -- --check`；`cargo test --workspace`（8 passed）；`cargo clippy --workspace --all-targets -- -D warnings`；`CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host cargo test -p codync-nshm official_host_smoke -- --nocapture`（1 passed，隔离 Host）；`nsh check`；`nsh test`（2 passed）；`nsh package --target macos --arch arm64 --out .nsh/out-final-validation --run`（成功打包并启动，后手动退出） | 仍只是迁移中的基础骨架。非聊天页面仍为通用数据字段展示，不是功能对等 UI；Bot 管理仅基础创建/删除/停止，无编辑表单；聊天仍缺 markdown、多种 Entry/审批/附件、队列等；托盘/账户/relay/SSH/语音/屏幕/workflows 等与跨平台回归未完成。没有做人工逐屏视觉和登录/凭证端到端验收 | 进行中 |
| 2026-12-02 本次复验 | NSH 窄视口聊天输入区响应式修正（导航侧栏 200px、输入框最小宽度 64px）；不改官方 Electron 代码 | `nsh --version`（0.8.0）；`cargo fmt --all -- --check`、`cargo check --workspace`、`cargo test --workspace`（8 passed）、`cargo clippy --workspace --all-targets -- -D warnings`；`nsh check`；`nsh test`（2 passed）；隔离官方 Host smoke：`CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host cargo test -p codync-nshm official_host_health_hello_and_sse_use_an_isolated_home -- --nocapture`（1 passed，随机 loopback port/临时 `CODYNC_HOME`）；`nsh package --target macos --out .nsh/out`，产物 `nsh-client/.nsh/out/Codync NSH.app`；`codesign --verify --deep --strict` 与 `file` 检查通过（arm64 Mach-O，bundle id `dev.codync.desktop.nsh`）；以临时 `CODYNC_HOME`、不可达 loopback Host、无效 Host binary 启动 `.app/Contents/MacOS/CodyncNSH`，存活 8 秒后主动终止，未碰生产 Host | 仍非完整成品；没有执行本机账户/relay、生产 Host、安装更新、多平台或完整逐屏手工验收。NSH package 有一个非阻塞警告：本机 `rust-objcopy` 因找不到 `libLLVM.dylib` 无法 strip 调试信息；`.app` 仍生成且签名结构验证通过。此前 `host_smoke_test` 被误写为集成测试 target，实际使用 `nshm/src/host_smoke_test.rs` 内的单元测试过滤器；无数据被删除 | 进行中 |

| 2026-12-02 本轮增量 | NSH 线程详情/发送/停止/重试 UI 与 Host API；Bot 设置扩展字段编辑；Routines 原生列表、每日 09:00 UTC 创建、启停/运行/删除；Workflows 原生列表、空白新建/启停/运行/删除；隔离官方 Host Bot 更新、附件、发送/历史、Routine 与 Workflow CRUD smoke | `cargo fmt --all -- --check`、`cargo check --workspace`、`cargo test --workspace`（9 passed）、`cargo clippy --workspace --all-targets -- -D warnings` 无问题；在 `nsh-client/` 内 `nsh check` 通过、`nsh test`（2 passed）；隔离官方 Host：`CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host cargo test -p codync-nshm official_host_bot_edit_attachment_and_chat_round_trip_use_isolated_home -- --nocapture`（1 passed；临时 `CODYNC_HOME`、临时 Host/随机 loopback port，覆盖创建/更新 Bot、上传附件、发送/历史、routine 创建/列表/暂停/运行/删除、workflow 创建/列表/停用/删除）；`cd nsh-client && ~/.local/bin/nsh package --target macos --arch arm64 --out .nsh/out-validation` 成功生成 `.app`（构建有 1 条非阻塞 warning）；`codesign --verify --deep --strict` 通过，Mach-O arm64、bundle id `dev.codync.desktop.nsh`；以临时 `CODYNC_HOME`、无效 host binary/token path 启动包内可执行文件，存活 8 秒后主动终止；未触碰生产 Host 与官方 Electron | Bot 设置仍有未结构化 JSON 字段；线程操作 UI 还没有官方 Host E2E 覆盖；Routine 暂只支持默认 UTC daily schedule，Workflow 无 canvas/editor/run history/step 详情；Host 事件到 UI 的重载一致性待端到端验证。完整矩阵、系统功能、多平台与发布验收均未完成 | 进行中 |

| 2026-12-03 收尾复验 | NSH 主窗口聊天输入区窄宽适配：输入框允许缩窄，确保“＋/发送”均出现在 headless 首屏；保留独立官方 Electron 快照 | `nsh --version` 为 `0.8.0 (9a8afff)`；`/opt/homebrew/bin/codync-host --version` 为 `2.56.0`；`cargo fmt --all` 后 `cargo fmt --all -- --check` 通过；`cargo check --workspace` 通过；`cargo test --workspace`（13 passed，5 suites）；`cargo clippy --workspace --all-targets -- -D warnings`（No issues found）；`cd nsh-client && ~/.local/bin/nsh check` 通过、`nsh test App.test.tsx`（1 passed）；`nsh package --target macos --arch arm64 --out .nsh/out-current` 成功，生成 `nsh-client/.nsh/out-current/Codync NSH.app`（NSH runner 有 1 条非阻塞 warning）；`codesign --verify --deep --strict` 通过，`file` 显示 arm64 Mach-O；用隔离临时 HOME、不可达 `127.0.0.1:1`、缺失 token file 启动包内二进制，存活 8 秒后主动停止 | 未连接生产 Host/真实 Bot；没有对当前桌面包做真实 Host 会话/Agent 回复、附件 UI、审批 UI 手工演示；没有屏幕截图/人工视觉确认，也未跑跨平台或正式签名公证、安装/更新/卸载测试。隔离 Host API/Native UI 测试的历史通过证据见表尾历史记录，未因仅调整视口而重新运行；完整迁移矩阵仍未完成 | 阶段切片可运行；全量迁移未完成 |
| 2026-12-03 先前隔离 E2E（历史结果） | 通过 `CODYNC_RUN_NSH_UI_E2E=1` 显式开启的 NSH 测试运行器验证官方 Host Bot 列表、聊天发送、线程创建/发送与返回；独立 Host smoke 覆盖 Bot 更新、附件、消息/历史、Routine/Workflow CRUD 与线程 transcript/send/rename/events | 历史记录：`CODYNC_RUN_NSH_UI_E2E=1 CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host CODYNC_TEST_NSH_BIN=/Users/Henry/.local/bin/nsh cargo test -p codync-nshm official_host_native_ui_chat_and_thread_round_trip_use_isolated_home -- --nocapture`（1 passed，456.55s）；`CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host cargo test -p codync-nshm official_host_bot_edit_attachment_and_chat_round_trip_use_isolated_home -- --nocapture`（1 passed）；均使用临时 `CODYNC_HOME` 与隔离 Host，不碰生产 Host | E2E fixture 默认为 `test.skip`，必须显式启用；该组件级/headless 测试不证明 native macOS 窗口视觉交互，不覆盖真实 Agent 凭据/回复、审批手工流或当前打包版本的人工验收。曾尝试用 REA 观察窗口，但缺 Screen Recording 与 Accessibility 权限，未获得截图/AX 证据 | 隔离测试通过；完整迁移未完成 |

| 2026-12-03 P0 UI / 本机预览包（早期状态，已由下方 Runtime 复验更新） | NSH 侧栏新增账号、手机配对、Cloud / Relay 入口；补充明示禁用的账号登录和一次性配对入口、只读 Host Cloud 状态展示与“尚未接入手机加密通道”说明；无协议 fake/mock；官方 Electron 保持干净 | `nsh check` 通过；在隔离 HOME、`CODYNC_URL=http://127.0.0.1:1` 下 `nsh test App.test.tsx`（3 passed）；`nsh test App.test.tsx --target macos`（3 passed，native host 有 3 条 Tokens unsupported 非阻塞警告）；`cargo fmt --all -- --check` 在协议线程修复并行编辑中的文件后通过；随后 `cargo check --workspace`、`cargo test --workspace`（27 passed、3 ignored，7 suites）及 `cargo clippy --workspace --all-targets -- -D warnings` 均通过；`nsh package --target macos --arch arm64 --out .nsh/out-priority-p0-final` 成功生成 `.app`；`codesign --verify --deep --strict` 通过，arm64 Mach-O；临时 HOME + 不可达 loopback Host 启动打包二进制存活 8 秒 | 当前 UI 仅为非交互/禁用占位，账号登录、真实 Pairing Offer/二维码/审批、设备列表、Cloud/Relay 控制和加密手机通道尚未接 Runtime；无真实账户/手机测试。协议文件编辑期间的短暂解析错误已由协议线程完成修复；最终只读 `cargo fmt --all -- --check`、workspace check/test/clippy 均通过。本次预览包由源码检查通过后重建 | 本机 UI 包可演示；手机互通未实现/未验收 |

| 2026-12-03 UI 对照/两阶段工作单起点 | NSH 主窗口框架与 icon rail 微调；新建全 UI 页面/状态矩阵、截图清单、评分办法与持续任务队列。未修改 `official-electron/` 或 `nshm/` | `rustfmt --edition 2024 --config skip_children=true nsh-client/src/lib.rs`（局部格式写入）；`cargo fmt --all -- --check` 通过；`cargo check --workspace` 通过；隔离 HOME/CODYNC_HOME 下 `nsh check` 通过、`nsh test App.test.tsx`（5 passed）、`nsh test App.test.tsx --target macos`（5 passed；NSH macOS runner 将 Tokens 标记为平台不支持并忽略）、`nsh test UiVisual.test.tsx --target macos`（1 passed），更新 11 张 NSH-only 截图；最新 Bot/聊天图 `nsh-client/.nsh/visual/nsh-01-bots.png` 已通过聊天分享文件发送。视觉手工复核发现空状态下 NSH 侧栏/主区与官方参考状态并不等价；屏幕评分未开始 | 官方实时窗口同尺寸/同状态截图不可用；官方仓库静态 `desktop-macos.png` 与 NSH 当前 Host 离线状态不匹配，不能评分；Computers/Network/Extensions/Usage/Settings 仍为 gap；Workflows/Threads 只有基础页；Routines/Library/Details、Voice/Screen/Island、Settings 子页及全局弹层系统未完整迁移；真实 Clerk/Keychain/iPhone/用户 Cloud 和正式签名仍独立未验收 | 两阶段持续进行；UI/功能都未达 100%，无逐页分数 |

全量文件名与未验收状态见独立 [`nsh-migration-inventory.md`](nsh-migration-inventory.md)；UI 逐页状态与证据见 [`nsh-ui-parity.md`](nsh-ui-parity.md)；功能状态只在代码 + 对应验证证据齐备时更新。

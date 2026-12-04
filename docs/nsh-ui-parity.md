# Codync NSH UI 对照与全功能迁移工作单

> 状态：持续进行中。此工作单把迁移拆为两个顺序阶段：先完成官方 UI 页面/状态的可追溯对照和结构收尾，再逐项实现官方功能 inventory。阶段可以交错处理已明确的阻塞，但不允许用 MVP、迁移计划或“有页面入口”代替通过验收。UI 与功能覆盖均未达到 100%；当前没有可报告的逐页相似度分数。
>
> 官方参考只读基线：`official-electron/`，desktop 2.56.0，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。检查页面时先读该基线源码，不修改 `official-electron/`；遵守项目既有协议所有权；仅为本轮 Bot/聊天闭环所必需的 Host 协议适配修改 `nshm/`，不迁移 Host 业务逻辑。格式验证只运行 `cargo fmt --all -- --check`，不执行 workspace 写入式格式化。
>
> 逐个交互元素的触发行为、权限/禁用边界与测试证据见独立矩阵：[`nsh-element-matrix.md`](nsh-element-matrix.md)。

## 本批 Bot / 聊天闭环与原生界面验收

本批接续已推送的 `25ea338`（前一批从 `592ac6c` 继续），NSH 保持项目锁定的 0.8.0。Bot 侧栏收敛为 30px 头像、状态点、名称/活动预览、搜索和系统筛选/新建菜单；固定项与自定义分组显示标题并支持本地持久化折叠，搜索临时展开匹配项。账户入口保留在 NavRail，电脑、Host 生命周期、配对和 Cloud 归入侧栏底部系统菜单。聊天顶栏只保留 Bot 名称、详情与操作菜单；历史分页、线程、Trace 和设置入口仍可达。消息操作改为按需原生菜单，支持复制、回复和反应；代码块使用 NSH 独立复制动作，图片通过认证的 `readUpload` 下载到临时目录后内联预览。Composer 按内容从 36px 增长至 164px，保留附件、发送/停止/队列和每 Bot 草稿；SSE 不重建输入框或未变化的模型菜单，模型目录异步读取并核对当前选择。保留群聊创建、成员选择、改名/删除与 Bot 设置字段往返，新增官方兼容 JSON 模板文件导入/导出；模板排除对话身份、登录配置和运行状态，导入先确认草稿。

隔离官方 Host **2.57.2** 的真实 Pi 模型流程通过：两轮连续上下文，原生界面切换模型/Thinking=high 后第三轮真实回复，24 项模型目录与 6 次 SSE partial 更新有脱敏证据。受控 ACP 另行通过原生流式/草稿/排队/撤回/停止/审批允许与拒绝测试，明确不是模型。HostFlow 的 `/usr/bin/false` 只验证失败恢复及管理/附件，不计为成功聊天；它还通过折叠、搜索和跨 headless/native 启动的持久化恢复。修复 Trace 抽屉被挤出、增量被主聊天过滤、撤回后旧气泡残留及停止后响应状态未清理。真实模型自身的长任务取消、排队与审批仍未单独验收。

本批新产物为 `.nsh/out-core-chat/Codync NSH.app`，不是旧 `out-preview` 或上一批 `out-native-chat`。该 arm64 开发包为 ad hoc 签名，`codesign --verify --deep --strict` 通过，隔离启动进程成功且已停止。真实模型截图为 `.nsh/visual/core-real-*.png`，受控状态机为 `core-controlled-*.png`，原生管理/折叠为 `native-*.png`；NSH 报告 WindowServer 图像为空并使用进程内原生渲染，另一次系统窗口抓图返回 `px_capture_unavailable`，因此不能称为系统屏幕截图验证。没有同状态官方配对图，不报告相似度分数。完整命令、日志、版本、测试边界及截图路径见 [本轮验收记录](nsh-native-chat-validation.md)。

## 两阶段完成定义

### 阶段一：逐页 UI 结构和对照证据

对每个官方路由、子页、独立窗口及关键弹层：

1. 记录官方入口/触发方式、视图源文件、布局层级、列表/详情栏关系、主要控件位置，以及空、加载、错误、离线、正常内容、确认/撤销等适用状态。
2. 建立可复现 NSH 路由；真实功能尚未接通时，页面必须标为 gap/blocked，不能以通用 Host JSON 面板伪装官方页面。
3. 在同平台/系统外观/语言/逻辑窗口尺寸/相同状态和等价数据下保存一对官方、NSH 截图；记录环境和证据路径。两张不同状态的截图只可作参考，不可用于相似度评分。
4. 以分项打分审核结构、分区层级、控件位置、状态反馈、视觉密度/图标。每项 0–5 分，按下文权重换算百分制。逐页目标至少 90；用户后续提出的“100% UI 对齐”按**所有清单页和状态有 NSH 对应、所有评分项有记录且总覆盖完整**作为最终门槛，90+ 是中间逐页视觉目标，不等同像素完全一致。系统原生控件的像素差异须单独记，不可用分数掩盖页面缺失。
5. 逐屏人工检查并在 matrix 记录复核者、日期、截图和分数。没有官方同状态参照，页面保持“未评分”。

结构/视觉分数定义：

| 维度 | 权重 | 5 分条件 |
|---|---:|---|
| 页面骨架/列关系 | 30% | 主框架、侧栏、详情区、窗口边界和尺寸关系与官方对应 |
| 信息层级/分区 | 25% | 分组、层级、顺序、标题和滚动区域对应 |
| 控件位置/路径 | 20% | 主要操作、工具栏、菜单和确认入口位置及主路径对应 |
| 状态呈现 | 15% | 对应空/加载/错误/主要状态，状态不伪报且反馈位置相符 |
| 密度/图标/排版 | 10% | 间距、字号、图标尺寸、状态徽标和视觉密度近似 |

每个维度：0 = 缺失/错误；1 = 仅有占位；2 = 大幅不同；3 = 结构大致对应但有明显差异；4 = 少量差异；5 = 有成对截图、实现检查和复核证据支持的相符。百分制 = `Σ(维度分 / 5 × 权重)`。页面分数缺一项、状态覆盖不全或截图不匹配时不计页面通过；不得仅用自动化文字断言替代视觉复核。

### 阶段二：全官方功能 inventory 逐项实现与验证

- 权威列表：[`nsh-migration-inventory.md`](nsh-migration-inventory.md)（官方 desktop 全部 renderer、设计系统、stores、shared、main、channel、preload、native helper、构建/打包相关逐文件索引）以及 [`nsh-migration-plan.md`](nsh-migration-plan.md) 中的功能矩阵。
- 为每个功能点记录：NSH 源码入口、行为/错误边界、对应官方来源、单元/集成/UI/端到端测试、命令和结果、手工验收、状态。状态只可为未开始/进行中/已移植待验证/阻塞/已验收；只有所有必要环境下测试和证据通过才改为已验收。
- UI 先完成只是功能实施蓝图，不代表功能已存在。不得删除官方 inventory 项来提高进度百分比；确需不迁移的项只能在用户明确批准后记为差异，不得暗自排除。
- 最终 100% 门槛：无未处理官方功能项、无 placeholder/gap、用户批准的每个差异均有记录；每项有回归证据；所有页面/弹层/状态通过阶段一；安全边界与平台测试完整。外部账户、真实 iPhone、服务凭据、签名/公证/平台 SDK 等不可获得时，明确列为阻塞并继续完成不依赖它们的实现和隔离测试，不能报告 100%。

## 阶段一页面与状态矩阵（当前源码核对）

`部分` = 有局部 NSH 页面/窗口骨架；`gap` = 显式迁移差距卡片；`不可达` = 相关分支/功能没有用户导航入口；截图字段只指 NSH 当前快照，官方配对截图尚无时保持未评分。

| ID / 官方页面或表面 | 官方主要来源 | 官方结构/状态范围 | 当前 NSH 对照结果 | 状态/证据 |
|---|---|---|---|---|
| UI-01 主窗口 chrome、路由、导航轨 | `views/ChatWindow.tsx`, `NavRail.tsx`, `WindowBar.tsx`, `chat-window.css`, `nav-rail.css`, `window-bar.css` | 46px WindowBar（Back/Forward/Toggle Sidebar）、64px 图标轨、8px page-frame；仅 Bots/Threads/Workflows 有左列表栏；Settings/Computers/Network/Extensions/Usage 页面占满主区；工作流入口可按 Host 能力隐藏，账户头像是菜单入口 | NSH 已实现 46px WindowBar（含 `‹`/`›` 历史导航与 `chat` 页 `☰` 侧栏折叠）、64px 导航轨、卡片 frame、SVG 线框图标与右上/轨内 `Account` 弹窗；所有主导航入口已接通对应页面，工作流能力 gating、更新/审批提示、搜索等缺失 | 部分；NSH `.nsh/visual/nsh-01-bots.png`；无同状态官方对照，未评分 |
| UI-02 Bots roster / empty / loading / offline | `views/BotRoster.tsx`, `ComputerRosterSection.tsx`, `HostStateView.tsx`, `ChatWindow.tsx` | 按电脑/分组呈现 Bot、图标/活动/未读/审批/排序；无电脑时 waiting；有电脑无 Bot 时欢迎空页（`.empty-detail`）；连接、版本错误和加载状态 | NSH 侧栏已改为紧凑头像/状态点/预览、搜索和系统新建/筛选菜单，固定项/自定义 section 标题；空态和离线引导保留，连接入口归入底部菜单 | 本轮 headless/native HostFlow 通过；`native-chat-connected.png` 为隔离 Host 在线原生渲染；分组折叠/搜索/持久化已通过；多电脑分组/拖拽排序未齐，无配对分数 |
| UI-03 Chat / composer / entry cards | `views/chat/ChatView.tsx`, `ChatRows.tsx`, `Composer.tsx`, `DecisionCard.tsx`, `PermissionCard.tsx`, `TraceView.tsx`, `chat.css`, `composer.css` | Bot 标题/状态、消息流、滚动/历史、Markdown/附件/审批/decision/trace、队列、composer 及工具/附件菜单 | 原生多行 Composer、每 Bot 草稿/附件/引用、发送/停止/队列，按需消息菜单、代码独立复制、认证图片预览；保留审批/Decision 和 Trace | 本轮 headless/native 验证多行发送、引用落盘、图片预览、历史入口通过；真实 Pi 三轮/模型与 Thinking/SSE 增量通过；受控 ACP 完整验证流式/草稿/队列/撤回/停止/审批，不冒充真实模型审批 |
| UI-04 Bot Details 面板与标签 | `views/chat/DetailsPanel.tsx`, `PanelPane.tsx`, `PanelTabs.tsx`, `WorkTimeline.tsx`, `ComputerTab.tsx` | Bot Details、computer、library、memory、settings、terminal/browser、线程标签、分屏/标签 chooser | NSH 已在聊天顶栏接入右侧 `details_panel`（Details 含 `WorkTimeline` 与 `retryWork`/`dropWork`、Computer 权限展示、Library 结构化列表、Memory 开关与 `memory`/`memoryFile` 只读正文查看、Settings）；分屏 Terminal/Browser 明确禁用 | 部分；`App.test.tsx` 验证切换与标签；未评分 |
| UI-05 Bot 新建/编辑/模板/导入/分组 | `views/bots/`, `BotRoster.tsx`, `NewBotView.tsx`, `BotEditorView.tsx`, `BotImport*` | 新建选择、编辑分区、模板、文件导入/冲突、分组和确认状态 | 系统菜单进入 Bot/群聊创建、成员选择、编辑/删除；配置模板白名单预填；名称/说明/分组、模型选项等字段接真实 API | HostFlow headless/native 创建、群聊改名/删除、Bot 设置重开回填、模板预填通过；文件导入/导出已实现且 JSON 读写回归通过；系统 picker 点选、完整字段及 sheet 结构未齐 |
| UI-06 Threads 列表/详情/开始 | `views/ThreadsPage.tsx`, `threads-page.css`, `views/ChatWindow.tsx` | 可搜索/分组/排序线程列表；详情 transcript、状态、审批、附件、操作 | NSH 有自绘左右区、创建和详情基础布局；筛选/分组/搜索/空/加载/错误和详细行样式未齐 | 部分；`nsh-02-threads.png` 为空 Host 状态；未评分 |
| UI-07 Workflows 列表/画布/运行 | `views/workflows/WorkflowsView.tsx`, `WorkflowList.tsx`, `WorkflowCanvas.tsx`, `WorkflowHud.tsx`, `WorkflowChat.tsx` | 电脑分组列表、画布节点/边、HUD、运行详情/步骤/历史、伴随聊天和等待电脑状态 | NSH 已补齐左列表 + 右详情双栏骨架、新建空白工作流（`createWorkflow`）、选中、启停、带输入参数运行、删除、`workflowRuns` 历史列表、`workflowRun` 步骤时间线、只读节点/连线拓扑、节点属性编辑与连线添加/删除（`saveWorkflowGraph`）及 `workflowVersion` 查看/恢复（`restoreWorkflowVersion`）；图形拖拽画布尚未迁移 | 部分/差距大；`nsh-03-workflows.png` 是空 Host 状态；未评分 |
| UI-08 Computers & devices | `views/settings/ComputersView.tsx`, `AuthorizedDevicesSection.tsx`, `CodyncCloudSection.tsx`, `SSHRow.tsx`, `PairingCode.tsx` | 本机/SSH/账户电脑卡；relay、授权设备、配对、语音、Screen、SSH 编辑 sheet、状态/移除/加入确认 | NavRail `Computers` 已迁移为 `computers_page`（This Mac 直连/授权设备/配对入口、Over SSH 本地 Profile 增删持久化、`~/.ssh/config` 扫描填入、`ssh -N -L` 端口转发启停与健康检查、Codync Cloud 状态与开关、Other computers in your account） | 部分；`App.test.tsx`, `.nsh/visual/nsh-07-computers.png`；无同状态官方对照，未评分 |
| UI-09 Network | `views/settings/NetworkView.tsx`, `NetworkCard.tsx`, `NetworkSheets.tsx` | Networks、成员/角色、邀请、Relay 状态和创建/确认 sheets | NavRail `Network` 已迁移为 `network_page`（支持 Host `networkView` 刷新、列表展示、`networkCreate`、`networkJoin`、`networkInvite`、`networkLeave` 真实 Host API 接线） | 部分；`App.test.tsx`, `.nsh/visual/nsh-08-network.png`；无同状态官方对照，未评分 |
| UI-10 Extensions / Marketplace | `views/marketplace/MarketplaceView.tsx`, `AgentSheet.tsx`, `LoginProfilesPanel.tsx` | Agents/Logins/Connectors/Skills tabs，电脑选择、搜索、目录列表、setup/install/key/terminal sheets | NavRail `Extensions` 已迁移为 `extensions_page`（Agents 含 `hello` backends / `agentAuth` 检查 / `loginProfiles` 列表 / `credentialLogins` 管理、Connectors 目录与自定义添加/移除、Skills 目录与自定义创建）；`AgentSheet` PTY 终端向导明确禁用 | 部分；`App.test.tsx`, `.nsh/visual/nsh-10-extensions.png`；无同状态官方对照，未评分 |
| UI-11 Usage | `views/settings/UsageLimits.tsx`, `views/usage/` | Provider 用量条、重置时间、登录 profile、排序/显示 chooser 和错误 | NavRail `Usage` 已迁移为 `usage_page`（Provider 配额进度条、重置时间、`Out of date` 标记、`loginProfiles` 分组、`services` 显示切换与 `setUsageOrder` 上下排序） | 部分；`App.test.tsx`, `.nsh/visual/nsh-11-usage.png`；无同状态官方对照，未评分 |
| UI-12 Settings > General | `views/settings/SettingsView.tsx`、`GeneralSettings` | Settings 专属侧栏：Personal / This Mac；账户、appearance、语言、chat、system、通知、Dock、Island 等分组 | NavRail `Settings` 已迁移为 `settings_page`，含 Personal（General、Voice chat）与 This Mac（Computer access、Updates）侧栏导航；`General` 已接入 `nsh-prefs.json` 本地持久化（主题、语言、字号、Usage 图标样式、分组、回复通知） | 部分；`App.test.tsx`, `.nsh/visual/nsh-09-settings.png`；无同状态官方对照，未评分 |
| UI-13 Settings > Computers / Network / Usage | 同上及 `ComputersView.tsx`, `NetworkView.tsx`, `UsageLimits.tsx` | 作为顶层 rail entry 展示，不显示 Settings 子侧栏 | NSH 顶层路由为 gap 卡片 | gap；分别见 UI-08/09/11 |
| UI-14 Settings > Computer access / Voice chat / Updates | `views/computer-access/ComputerAccessView.tsx`, `settings/VoiceChatSettingsView.tsx`, `UpdateSettings` | Settings 左侧分组、规则/权限安全说明、语音设置、更新进度/版本/错误 | NSH 没有独立导航/专属视图；fallback gap 可能可由内部路由打开但无可见入口 | gap/不可达；未截图 |
| UI-15 Routines / Later | `views/routines/RoutinesView.tsx`, `RoutineEditorView.tsx` | Later follow-ups、列表/编辑 sheet、时区/cron/Webhook、运行历史/失败与空/加载状态 | NSH 有列表/固定每日任务创建与基本启停，分支无应用入口；排程/编辑/运行历史不完整 | 部分/不可达；无当前截图 |
| UI-16 Library / Artifacts | `views/library/LibraryView.tsx`, `chat/DetailsPanel.tsx` | Details 面板内日期分组文件/artifacts、预览/编辑/版本/导出、空/错误 | NSH 无 Details 面板；页面分支为 gap，且没有用户入口 | gap/不可达；未截图 |
| UI-17 Account / welcome / sign-in | `AccountWelcomeView.tsx`, `NavRail.tsx` AccountButton, `store/account.ts` | 首次账户引导；头像菜单显示签入/登出/删除；账户状态/错误 | 账户入口保留 NavRail 头像菜单和独立账户页，侧栏不再堆放账号/Cloud/Relay 大按钮 | App.test headless/native 隔离态通过；真实 Clerk/Keychain 登录和设备登记未验收 |
| UI-18 Phone pairing / approvals / authorized devices | `PairingWindow.tsx`, `PairingCode.tsx`, `ComputersView.tsx` 下设备区 | 独立 PairingWindow、二维码和过期、请求设备/六位码、确认、授权设备列表/撤销 | NSH 使用主窗口页面而非独立窗口；Host offer/审批/撤销接线且有过期隐藏；官方 Computers 整合页面缺失 | 部分；`nsh-10-pairing.png` 为离线状态；真实 iPhone 未验收 |
| UI-19 Calls / voice / dictation | `views/call/CallView.tsx`, `settings/VoiceChatSettingsView.tsx`, `chat/Composer.tsx` | 呼叫/设备音频、转写、搜索结果、连接/失败/结束、voice settings、输入快捷键 | NSH 仅 fallback gap，无呼叫窗口和 native audio UI | gap；无截图 |
| UI-20 Screen viewer / Computer Use | `views/screen/ScreenViewer.tsx`, `computer-access/` | 实时画面、屏幕切换、缩放/输入、授权、暂停/恢复/断线 | NSH 无 viewer；fallback gap | gap；无截图 |
| UI-21 Island / notch | `views/island/IslandWindow.tsx`, `IslandViews.tsx` | 独立浮窗、紧凑/展开/语音/审批/动画/层级状态 | NSH 未实现独立窗体或 Island | gap；无截图 |
| UI-22 全局搜索/查找/上下文菜单/Sheets/Dialogs | `SearchPalette.tsx`, `FindBar.tsx`, `views/*Menu*`, `components/Overlay.tsx` | 命令搜索、聊天查找、菜单、确认框、modal stack、键盘/焦点及错误提示 | WindowBar 已接入全局 `SearchPalette`（`🔍 搜索` 支持 Bots 与页面快速检索跳转）；已有 `alert_dialog` 确认弹窗；聊天内 `FindBar` 与完整右键菜单待补齐 | 部分；`App.test.tsx` 验证搜索跳转；未评分 |
| UI-23 Host recovery/startup/update/error | `HostStateView.tsx`, `StartupRecovery.tsx`, `RenderBoundary.tsx`, `UpdateButton.tsx`, `WhatsNew*` | Host 安装/启动/不可达/崩溃恢复、版本不兼容、更新/重启进度/失败、应用级错误 | NSH 有 Host 状态/启动停止基础控件，无完整 recovery/update/app error 视图 | 部分；未覆盖状态截图 |
| UI-24 tray/system menu/notifications | `src/main/tray.ts`, menu/notification modules, `tray-summary.ts` | 托盘菜单、Bot/审批/用量摘要、通知和系统快捷入口 | NSH 无 tray/menu/notifications | gap；不可用截图 |

### 当前截图目录与证据限制

NSH 原生截图由隔离 `nsh test nsh-client/UiVisual.test.tsx --target macos` 生成，逻辑窗口 1200×800 点、PNG 2400×1600 像素，文件位于仓库根目录 `.nsh/visual/`（仅作本地视觉检查，不纳入 Git 交付）：

- `.nsh/visual/nsh-01-bots.png` — Bots 空态（Host 未连接，含 WindowBar `‹`/`›`/`☰` 与 `.empty-detail`）
- `.nsh/visual/nsh-02-threads.png` — Threads 空列表
- `.nsh/visual/nsh-03-workflows.png` — Workflows 空列表（新建按钮明确禁用）
- `.nsh/visual/nsh-04-account.png` — 隔离账户页（官方账户 API 已配置、尚未登录态）
- `.nsh/visual/nsh-05-pairing.png` — 隔离 Host 离线、无假二维码
- `.nsh/visual/nsh-06-cloud-relay.png` — 隔离、无真实远程电脑
- `.nsh/visual/nsh-07-computers.png` — Computers & devices（This Mac / Over SSH 禁用 / Cloud / 账户电脑）
- `.nsh/visual/nsh-08-network.png` — Network（刷新禁用态、创建/加入禁用态）
- `.nsh/visual/nsh-09-settings.png` — Settings（Personal / This Mac 左侧栏与 General 面板）
- `.nsh/visual/nsh-10-extensions.png` — Extensions（Agents / Connectors / Skills 标签与搜索栏）
- `.nsh/visual/nsh-11-usage.png` — Usage（Host 未连接/Provider 用量列表视图）

官方静态参考图：`official-electron/docs/screenshots/desktop-macos.png`（2200×1520 px），展示旧版暗色主题且含多个 Bot 的官方示例；与当前 `official-electron/apps/desktop` 源码（含 46px WindowBar 与 64px NavRail 的浅色/自适应框架）及离线 NSH 截图均非同一状态/版本，不能用于配对评分。官方应用窗口本轮仍未获得同条件现场截图，故**除源码结构核对外，没有任何一页完成可打分的同状态逐页官方截图对照**。

## 阶段一下一轮工作队列

- [ ] UI-25 统一官方路由/状态枚举：逐项确认 `AppPage`、Settings 子页、Details panel tab、独立窗口、Sheets、menus 和 Host/error recovery 的每一个入口，不可达页面先接到与官方一致的入口。
- [ ] UI-26 优先复核官方主窗口 1200×800 逻辑尺寸：Bots roster/empty/waiting/connected、Chat + composer、Threads list/detail、Workflows list/canvas、Settings/Computers/Network/Extensions/Usage。先处理当前 NSH 和官方列关系/层级的显著差异。
- [ ] UI-27 实现 Settings 子导航、Computers/Network/Usage 顶层各自结构、Details 面板、Routine/Library 的真实入口；移除仅作迁移说明用的页面作为正式页面（保留开发期 gap 检查需要）。
- [ ] UI-28 取得官方同尺寸、同状态的可用截图或由用户授权/提供；没有官方依赖时先推进不依赖外部环境的页面结构和 NSH 自身截图。不得关闭或干预现有官方 app 进程。
- [ ] UI-29 每页添加 NSH visual test：空/加载/错误/主状态；用真实隔离 Host fixtures，不伪造 `SignedIn`/paired/Cloud state。为真实账户/真实 Host 独有状态单独标记 blocked。
- [ ] UI-30 每页配对官方/NSH 截图、逐项 rubric 评分、人工复核签字；目标≥90，最终全页覆盖；未配对页无分数。
- [ ] UI-31 每次布局改动后重跑隔离 `nsh check`、`nsh test App.test.tsx`、`nsh test UiVisual.test.tsx --target macos`、`cargo fmt --all -- --check`、`cargo check --workspace`，并更新证据/截图路径。

## 阶段二执行跟踪

阶段一基线完成/冻结前不把任一阶段计为完成。随后按照 [`nsh-migration-inventory.md`](nsh-migration-inventory.md) 的每个官方文件及 [`nsh-migration-plan.md`](nsh-migration-plan.md) 的功能 ID 逐行展开验收，至少覆盖 WIN/NAV/BOT/CHAT/THREAD/WORK/EXT/ROUT/LIB/SETTINGS/SCREEN/ISLAND/TRAY/SYS/DATA/DIST。当前首批明确未完成项包括：完整 Chat Entry/流式处理、完整 Bot roster/editor/import/memory、Threads 搜索/过滤/详情、Workflows canvas/runs、Extensions 向导、Routines schedule/records、Library/artifacts、Settings/Access/Voice/Usage/Updates、SSH、Screen/Call/Island、tray、文件剪贴板/拖放/通知/更新、状态恢复/多平台安装。

账户和手机安全验证按独立验收层次记录，不互相代替：隔离单测与临时 Host；macOS native UI 测试；开发 `.app` 签名/启动 smoke；真实 Clerk OAuth 与 Keychain 会话；真实 iPhone 扫码/审批/撤销；真实 Cloud Relay/端到端消息和断线恢复；正式 Developer ID 签名/公证/安装升级/卸载。后几类如缺凭据、设备、服务端 callback allowlist 或 Apple 签名环境，标为环境阻塞，不把前几类结果提升为真实设备通过。

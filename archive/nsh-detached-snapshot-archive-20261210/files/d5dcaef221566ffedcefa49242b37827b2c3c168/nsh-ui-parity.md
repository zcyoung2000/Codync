# Codync NSH UI 对照与全功能迁移工作单

> **2026-12-06 用户最新顺序：功能先齐，非阻断性美化后置。**当前执行队列以 [功能与验收计划](/Users/Henry/code/Codync/.nsh/worktrees/message-files-joint-20261206/docs/nsh-migration-plan.md)顶部为准，不再按“先逐页 UI 对照完，再实现功能”推进。先补真实功能缺口及明日可用必需的启动/聊天/数据安全验收；颜色、像素、图标、动画、间距精修和无实证瓶颈优化后置。截图模型视觉仍是实际 UI 放行门槛，不能用功能优先跳过；旧熔断未解除，未有新截图就明确未视觉验收，不重跑旧目标。当前已发 ReadFile RC 的包完整性通过，但尚无该包原生启动/联网/视觉结论，不因此重包或重发。

最新增量：[窗口 chrome / 账户确认边界](nsh-window-chrome-account-validation.md)。按用户最新要求移除顶部工具栏及前进/后退，保留原生 macOS 标题栏与系统交通灯；搜索/侧栏切换迁到导航轨顶部，Bot 操作/详情菜单留在 Bot 侧栏标题区。UI 截图是 NSH native test 进程内绘制，不含 WindowServer 真实交通灯，不宣称已实拍其位置。上一批远程回复、反应、Agent 文件与队列仍见[远程对话专项](nsh-remote-conversation-validation.md)。

> 最新 UI 验收边界：源码参考官方 `WindowBar.tsx` / `NavRail.tsx` 和 NSH 0.8.0 `TitleBarOptions.controls_offset`；不是用假圆点模拟红绿灯。上栏不存在；Back/Forward 按明确反馈删除，路由仍可用导航轨与全局搜索。没有官方同状态截图配对，不打分、不报相似度。

> 状态：持续进行中。本批最高优先级是 Bot 管理与聊天的可用闭环，UI 与功能交错推进，不以外围模块扩展代替它。按用户最新方向，参考官方结构和信息层级、多用原生组件，不要求机械复制 Web 像素。下列全量清单保留为长期跟踪；“有页面入口”不等于通过验收，当前没有可报告的逐页相似度分数。
>
> 官方参考只读基线：`official-electron/`，desktop 2.56.0，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。检查页面时先读该基线源码，不修改 `official-electron/`；遵守项目既有协议所有权；本批保持 `nshm/` 只读，不迁移 Host 业务逻辑。格式验证只运行 `cargo fmt --all -- --check`，不执行 workspace 写入式格式化。
>
> 逐个交互元素的触发行为、权限/禁用边界与测试证据见独立矩阵：[`nsh-element-matrix.md`](nsh-element-matrix.md)。

## 本批 Bot / 聊天闭环与原生界面验收

本批接续已推送的 `b2cbf471`，NSH 仍为 0.8.0。上批单层 46px 工具栏、64px 导航轨、264px 侧栏、820px 内容列、80px 空稿 Composer 和比例图片布局保留。本批按官方 `lib/message-preview.ts` 净化首行预览，修复侧栏 `**640×400**` 标记；复制从 pbcopy 改到 NSH 平台剪贴板，测试不再越过隔离边界。文件选择增加取消/错误/超限反馈和路径去重。

**2026-12-05 当前工作树收尾：**workspace 81 passed / 3 ignored、NSH check、App headless/native 各 6/6、11 路由视觉和双语聊天 fixture 均通过；截图已复核，arm64 ad-hoc `.app` 重建/严格签名/隔离启动通过。新加群聊键盘候选的方向键/Escape 仍未 Host 验收；既定熔断未解除，不能以此声称键盘交互已可用。安装包、证据及未验收边界见[本轮收尾记录](nsh-window-chrome-account-validation.md)。

群聊增加完整姓名 @ 候选和真实 author 标记。实际 Host 2.57.2 + 确定 ACP 验证普通双成员、@Beta、引用 Beta、@everyone 四种路由，引用 author/反应真实落库，成员个人 lane 无群消息；ACP 非模型。状态机实测还修复了晚 HTTP 确认覆盖 SSE sent 导致旧撤回按钮的竞态，仅改客户端 UI 投影，未改 nshm。

本地工作后仅一次有界真实 Pi 运行：上下文前两轮、原生第三轮回复、第四轮忙碌入队/撤回/停止均通过，9 次 SSE partial，源配置哈希不变。**Pi 未触发审批**，真实审批/真实模型多 Agent 群聊仍未验收；受控 ACP 的审批 yes/no 单独计。系统 picker 点选和 general pasteboard 仍受阻：原生测试未呈现可操作面板，独立工作台启动审批卡超时、未启动；没有重试模型或改全局设置。

新包 `.nsh/out-local-interactions/Codync NSH.app` 已重建、严格签名校验和隔离离线启动。43 个 Rust 测试通过、3 ignored；App 6+6、11 路由和各 Host/受控/本地/正常场景测试通过。当前机器报告在 `.nsh/validation-interactions/`，详细结果、未通过项和账号/设备前置条件见 [本轮检查记录](nsh-native-chat-validation.md)。`interactions-real-*.png` 为本批真 Pi，`interactions-group-fixture.png` 与 normal-scene 为非模型；聊天图是进程内原生渲染，系统截图工具失败。官方 Scout 仍为上批不同对话的参考，无同状态成对依据，不评分或宣布全功能完成。

## 两阶段完成定义

### 阶段一：逐页 UI 结构和对照证据

对每个官方路由、子页、独立窗口及关键弹层：

1. 记录官方入口/触发方式、视图源文件、布局层级、列表/详情栏关系、主要控件位置，以及空、加载、错误、离线、正常内容、确认/撤销等适用状态。
2. 建立可复现 NSH 路由；真实功能尚未接通时，页面必须标为 gap/blocked，不能以通用 Host JSON 面板伪装官方页面。
3. 在同平台/系统外观/语言/逻辑窗口尺寸/相同状态和等价数据下保存一对官方、NSH 截图；记录环境和证据路径。两张不同状态的截图只可作参考，不可用于相似度评分。
4. 有有效同状态配对后，可以按下表记录结构、信息层级、控件、状态和视觉密度的内部评估；未配对不打分。用户最新方向是不必一比一、参考原版并多用原生组件，不能把历史 90/100 的规划数字说成当前用户验收结论。原生控件的合理差异单独说明，不以分数掩盖缺页或失效操作。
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
| UI-01 主窗口 chrome、路由、导航轨 | `views/ChatWindow.tsx`, `NavRail.tsx`, `WindowBar.tsx`, `chat-window.css`, `nav-rail.css`, `window-bar.css` | 官方有 46px WindowBar（Back/Forward/Toggle Sidebar）、64px 图标轨与 8px page-frame；该 toolbar 是官方源码依据，不代表 NSH 必须保留 | 本批按用户明确反馈移除 46px 可见 toolbar 与 Back/Forward；macOS 主窗启用 NSH 原生 hidden titlebar，AppKit 控件用 `controls_offset` 下移，不画交通灯假控件。全局搜索/侧栏切换移至 NavRail 顶部；Bot 操作/详情菜单移至 Bot 侧栏标题区。账户入口仍在轨底部 | App headless/native、HostFlow headless/native、正常双语视觉 fixture 通过；无实拍交通灯画面、无同状态官方截图配对；不评分 |
| UI-02 Bots roster / empty / loading / offline | `views/BotRoster.tsx`, `ComputerRosterSection.tsx`, `HostStateView.tsx`, `ChatWindow.tsx` | 按电脑/分组呈现 Bot、图标/活动/未读/审批/排序；无电脑时 waiting；有电脑无 Bot 时欢迎空页（`.empty-detail`）；连接、版本错误和加载状态 | NSH 侧栏已改为紧凑头像/状态点/预览、搜索和系统新建/筛选菜单，固定项/自定义 section 标题；空态和离线引导保留，连接入口归入底部菜单 | 本轮 headless/native HostFlow 通过；`normal-scene-*.png` 为正常 fixture 主图（非模型）；旧 `native-chat-connected.png` 不作本轮成果；分组折叠/搜索/持久化已通过；多电脑分组/拖拽排序未齐，无配对分数 |
| UI-03 Chat / composer / entry cards | `views/chat/ChatView.tsx`, `ChatRows.tsx`, `Composer.tsx`, `DecisionCard.tsx`, `PermissionCard.tsx`, `TraceView.tsx`, `chat.css`, `composer.css` | Bot 标题/状态、消息流、滚动/历史、Markdown/附件/审批/decision/trace、队列、composer 及工具/附件菜单 | 原生多行 Composer、每 Bot 草稿/附件/引用、发送/停止/队列，按需消息菜单、代码独立复制、认证图片预览；保留审批/Decision 和 Trace | 本轮 headless/native 验证多行发送、引用落盘、图片预览、历史入口通过；本批真实 Pi 原生第三轮、停止、入队/撤回通过，9 次增量、模型/Thinking 配置有证据；真实审批未触发。确定 ACP 另证四种真实 Host 群路由与引用/反应，非模型；系统 picker/general clipboard 仍受阻 |
| UI-04 Bot Details 面板与标签 | `views/chat/DetailsPanel.tsx`, `PanelPane.tsx`, `PanelTabs.tsx`, `WorkTimeline.tsx`, `ComputerTab.tsx` | Bot Details、computer、library、memory、settings、terminal/browser、线程标签、分屏/标签 chooser | NSH 保留右侧 `details_panel` 和 5 标签；本批其入口从已删除 WindowBar 移到 Bot 侧栏标题区「聊天操作 → 切换 Bot 详情面板」；分屏 Terminal/Browser 仍明确禁用 | `App.test.tsx` headless/native 验证切换与标签；无同状态官方对照 | 部分；待补齐分屏多窗格、WorkTimeline 与 Artifact 预览 |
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

阶段划分用于长期跟踪，不阻止 Bot/聊天 UI 与功能交错交付；未验证项不记为整体完成。全量迁移仍按照 [`nsh-migration-inventory.md`](nsh-migration-inventory.md) 的每个官方文件及 [`nsh-migration-plan.md`](nsh-migration-plan.md) 的功能 ID 逐行展开验收，至少覆盖 WIN/NAV/BOT/CHAT/THREAD/WORK/EXT/ROUT/LIB/SETTINGS/SCREEN/ISLAND/TRAY/SYS/DATA/DIST。当前首批明确未完成项包括：完整 Chat Entry/流式处理、完整 Bot roster/editor/import/memory、Threads 搜索/过滤/详情、Workflows canvas/runs、Extensions 向导、Routines schedule/records、Library/artifacts、Settings/Access/Voice/Usage/Updates、SSH、Screen/Call/Island、tray、文件剪贴板/拖放/通知/更新、状态恢复/多平台安装。

账户和手机安全验证按独立验收层次记录，不互相代替：隔离单测与临时 Host；macOS native UI 测试；开发 `.app` 签名/启动 smoke；真实 Clerk OAuth 与 Keychain 会话；真实 iPhone 扫码/审批/撤销；真实 Cloud Relay/端到端消息和断线恢复；正式 Developer ID 签名/公证/安装升级/卸载。后几类如缺凭据、设备、服务端 callback allowlist 或 Apple 签名环境，标为环境阻塞，不把前几类结果提升为真实设备通过。

## 远程文件、审批和运行设置增量（基线 2f6b2a1）

新增真实加密上传/下载与内联预览、服务端选项驱动的审批允许/拒绝、Agent 能力菜单及模型/Thinking 高级配置。断线、回执丢失、重连、撤销与禁止重放由同一 native surface + 真隔离 Host + 确定 ACP 验证；真实模型、正常 Clerk 登录后的 RemoteRuntime UI 全链路与 iPhone 仍未验收。账户页增加登录/登记明确确认、callback 去重和按用户隔离的本次登记状态。新增 15 条边界单测，workspace 64 passed / 3 ignored；本批必要回归结果、fixture 边界、截图与未完成项见 [新专项记录](nsh-remote-features-validation.md)。前文 Pi、群聊、配对及私有 Relay 等为历史证据，不重复计作本批成果。系统 picker/general clipboard 保持未验收，没有重试启动审批或换通道。

## 加密远程对话与配对轮询增量（2f6b2a1 历史批次）

本批补齐真正的远程 Bot/历史初始回放、按认证电脑与连接世代隔离的加密文字/历史/停止、显式重连与不重放策略，以及配对请求自动刷新。新增 macOS native 配对发现/确认 + 真实隔离 Host/加密协议 peer/客户端镜像整合；另跑隔离私有 Relay。完整步骤、证据分层及仍缺的 Clerk/Keychain/真实手机/生产 Cloud 验收见 [专项记录](nsh-remote-access-validation.md)。native 测试截图为 SDK 进程内 render，不能当 WindowServer 实拍或官方同状态对照；没有相似度分数。系统 picker/general clipboard 启动审批仍未验收，未换通道或重试卡片。

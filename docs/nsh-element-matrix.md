# Codync NSH 逐元素行为矩阵（Element Behavior Matrix）

> 基线对照：`official-electron/`（2.56.0, commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`）vs `nsh-client/src/lib.rs`。
> 本文档独立跟踪**每个交互元素**的行为、状态、权限边界、副作用与测试证据；不允许仅凭“外观存在”认定对齐，未实现功能必须明确禁用并说明原因。

## 1. 顶部窗口栏（WindowBar）与全局导航轨（NavRail）

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| WindowBar | `Back` (`WindowBar.tsx:27`) | 回退到上一访问页面/Bot（`travel(-1)`） | 28px SVG 后退（`label:后退`, `nsh-client/src/lib.rs`）；操作 `visit_history`/`visit_index` | 无历史时禁用（`guarded_action_button`） | `cargo check/test`, `UiVisual.test.tsx` | 尚未记录同页内切换不同 Bot 的子历史 |
| WindowBar | `Forward` (`WindowBar.tsx:28`) | 前进到下一访问页面/Bot（`travel(1)`） | 28px SVG 前进（`label:前进`） | 无前进历史时禁用 | `cargo check/test` | 同上 |
| WindowBar | `Toggle Sidebar` (`WindowBar.tsx:29`) | 折叠/展开左侧列表栏（`setListHidden`） | 28px SVG 侧栏按钮（`label:切换侧边栏`），切换 `sidebar_hidden`；同一工具栏的 SVG 搜索（`label:打开全局搜索面板`） 打开 `SearchPalette` 快速跳转 Bots 与页面 | 仅 `chat` 页显示侧栏切换；搜索面板全局可用 | `App.test.tsx`, `nsh-01-bots.png` | Threads/Workflows 尚未接侧边栏折叠 |
| NavRail | `Bots` (`NavRail.tsx:25`) | 切到 `bots` 页；重复点击可切换列表 | `rail_nav_button("B", "Bots")`；切到 `"chat"` 并重选当前 Bot | 始终可用 | `App.test.tsx`, `UiVisual.test.tsx` | 缺未读/审批红点与重复点击折叠 |
| NavRail | `Threads` (`NavRail.tsx:26`) | 切到 `threads` 页并加载线程列表 | `rail_nav_button("T", "Threads")`；`push_page("threads")` + `load_page("threads")` | 始终可用；离线时显示 Host 提示 | `UiVisual.test.tsx` (`nsh-02-threads.png`) | 缺线程角标计数 |
| NavRail | `Workflows` (`NavRail.tsx:27`) | 按 `hello.workflows` 能力显示/隐藏；切到 `workflows` | `rail_nav_button("W", "Workflows")`；`push_page("workflows")` + `load_page("workflows")` | 始终显示 | `UiVisual.test.tsx` (`nsh-03-workflows.png`) | 需按 Host 能力 gating 显示 |
| NavRail | `Computers` (`NavRail.tsx:28`) | 切到 `SettingsView('computers')` | `rail_nav_button("C", "Computers")`；切到 `"computers"` 并刷新本地与账户电脑 | 始终可用；内部未迁移项禁用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-07-computers.png`) | 缺 SSH profile 增删改与电脑移除二次确认弹窗 |
| NavRail | `Network` (`NavRail.tsx:29`) | 切到 `SettingsView('network')` | `rail_nav_button("N", "Network")`；切到 `"network"` 并加载 `networkView` | 始终可用；离线时刷新禁用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-08-network.png`) | 缺 `NetworkSetupSheet` 创建/加入/规则编辑 |
| NavRail | `Extensions` (`NavRail.tsx:30`) | 切到 `MarketplaceView` | `rail_nav_button("E", "Extensions")`；支持 `Agents`（`hello` backends + `agentAuth` 检查 + `loginProfiles` 展示 + `credentialLogins` 管理）、`Connectors`（自定义添加及安装/移除）、`Skills`（自定义创建及安装） | 始终可用；`agentSetup` 依赖 Host PTY 实时终端（`termInput`/`termResize`/`termClose`）及 xterm 渲染，暂明确禁用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-10-extensions.png`) | 待接入 `nsh` 终端控件与 `agentSetup` PTY 流 |
| NavRail | `Usage` (`NavRail.tsx:31`) | 切到 `SettingsView('usage')` | `rail_nav_button("U", "Usage")`；切到 `"usage"` 并加载 `usage` | 始终可用；离线时显示 Host 提示 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-11-usage.png`) | 已支持用量条、`loginProfiles` 与 `services` 显示切换及 `setUsageOrder` 上下排序 |
| NavRail | `Settings` (`NavRail.tsx:58`) | 切到 `SettingsView('general')` | `rail_nav_button("⚙", "Settings")`；切到 `"settings"` | 始终可用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-09-settings.png`) | 缺 prefs 持久化与原生语音引擎 |
| NavRail | `AccountButton` (`NavRail.tsx:67`) | 弹出账户头像菜单（登录/退出/删号） | `👤` (`label:Account`) 切换 `account_popover` | 按 `AccountPhase` 展示已登录/未登录/未初始化入口 | `App.test.tsx` 验证弹出 `查看账户状态` | 待补齐弹窗内直接触发 OAuth/退出/删号 |

## 2. Bots 侧栏与空态 / 对话主区（ChatWindow / ChatView / Composer）

本节已按本轮真实隔离 Host 2.57.2 + NSH 0.8.0 验证更新；详见 [验收记录](nsh-native-chat-validation.md)。原版 2.56.0 源码只读参考；已取得隔离 WKWebView 的官方 Scout demo 图，但对话不同、不是 Electron 包图，不作同状态评分。本轮检查见 `.nsh/validation-visual/`；真实 Pi 第三轮本轮被限流阻断，不能沿用上一批三轮成功结论。

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Bots 侧栏 | 新建菜单 (`ChatWindow.tsx`, `NewBotView`) | 新建 Bot / 群聊 / 导入 | 系统 `MenuButton` → Bot/群聊表单 → 真实 `createBot`；新建菜单另有模板文件导入；聊天操作菜单提供模板预填和文件导出（导入先确认草稿） | 离线禁用；名称必填；群聊必须选成员；删除有系统确认 | `HostFlow.test.tsx` headless/native 创建、群聊编辑删除、模板预填通过 | 模板 JSON 文件往返/过滤通过 Rust 回归；系统 picker 点选未自动实机验收；模板库、电脑选择器待补 |
| Bots 侧栏 | Bot 行 (`BotRow.tsx`) | 头像/活动/未读/分组；选择与搜索 | 30px 9×9 点阵头像 + 状态点 + 名称/真实消息预览；54px 标题区，搜索默认收起、点击展开，收起清查询；搜索名称/Agent/分组；系统筛选全部/未读/运行/群聊/隐藏；固定与 section 分组标题；本地持久化折叠，搜索临时展开匹配项 | 失败 activity 不算运行；识别 Host 删除 tombstone | Rust 筛选/失败/删除回归测试；HostFlow 跨 Bot 草稿和分组字段通过 | HostFlow headless/native 已验折叠、搜索和持久化/重启恢复；行右键、拖拽排序、多电脑分组待补 |
| Bots 侧栏 | 电脑 / 连接 / Host 生命周期 | 刷新、启动/停止、配对、Cloud | 底部「电脑与连接」系统菜单；账户入口保留在 NavRail；完整 Host 状态在电脑页，不再以状态行挤占消息区；操作反馈用 5 秒浮层，离线禁用/引导保留 | 停止仅允许托管 Host；菜单禁用状态随在线状态更新 | `App.test.tsx` headless/native；Host 所有权单测 | Cloud、真实配对/手机互通仍未验收 |
| Chat 空态 | `.empty-detail` (`ChatWindow.tsx:502`) | 无选中 Bot 时展示角色徽标、引导语、New bot 按钮 | 展示 `c/o/d` 徽标、Host 连接提示、禁用/可用 `新建 Bot`、离线时 `启动本机 Host` | Host 离线时 `新建 Bot` 禁用 | `nsh-01-bots.png` 视觉确认 | 正常主图为 normal-scene-*.png（明确 fixture 非模型）；真实 Pi compact/grown 为本轮两轮历史，第三轮限流；无同状态官方对照 |
| Chat 顶栏 | 工作线程 / Trace | 打开线程页或执行记录 | 收入「聊天操作」系统菜单；线程路由/加载和可见 Trace 抽屉均保留；Trace 独立显示流式增量/工具文本并合并历史 | 操作菜单始终可用 | `App.test.tsx` headless/native | 线程详细功能的完整迁移仍未完成 |
| Chat 顶栏 | `详情` (`ChatView`) | 打开右侧 `DetailsPanel` | 单层 46px WindowBar 内 SVG 按钮（`label:切换 Bot 详情面板`）切换右侧 `details_panel`（Details/Computer/Library/Memory/Settings 5 标签） | 未选中 Bot 时显示提示；未迁移子能力（Memory 文件编辑、Terminal/Browser 分屏）明确禁用 | `App.test.tsx` 验证切换与标签、`cargo test` | 待补齐分屏多窗格、WorkTimeline 与 Artifact 预览 |
| Chat 顶栏 | 编辑 / 模板 (`BotEditorView`) | 编辑当前配置；作为模板新建 | 系统菜单打开 Bot 设置或群聊成员表单；保留名称、说明、Agent、模型、modelOptions、目录、分组、权限等；模板使用官方兼容设置白名单，排除对话 ID、登录身份和运行状态 | 未选中 Bot 时禁用；保存要求在线；删除系统确认 | HostFlow 实际修改名称/说明/分组、重开回填、删除通过；群聊保存/删除通过 | 仍为页面表单；更多官方字段/模板库未齐；文件导入导出已实现，picker 点选未自动实机验收；2.57 legacy permission 被 Host 移除 |
| Chat 顶栏 | 更早历史 | 分页加载聊天历史 | 「聊天操作 → 加载更早消息」调用 `load_older` | 离线/无 Bot 时禁用 | HostFlow 实际调用历史分页通过；Rust Host history 烟测 | 自动滚动顶部加载、无更多历史的显式状态待补；未做大量历史压力测试 |
| Chat 消息区 | Markdown / 附件 / 消息菜单 / 审批 | 代码复制、附件查看、回复/反应和审批决策 | NSH TextView 代码块独立复制；认证读取图片后内联预览；气泡外菜单悬停出现，支持复制/回复/反应；用户右对齐、助手左对齐，内容列 820px；附件移出文字气泡，图片保留比例且不放大小图，最大 320×220px；保留审批/Decision 卡 | 只有 user/agent 可回复；在线才可回复/反应；审批仅待处理可提交 | HostFlow 图片预览与引用落盘通过；附件 readUpload 字节一致；既有审批/SSE/筛选 Rust 测试 | 代码复制用框架内置能力，未读系统剪贴板验收；本轮真实 Pi 两轮及 5 次 SSE 增量成功，原生第三轮限流失败未重试；审批允许/拒绝已由受控 ACP 原生验证，真实模型审批和全部 Entry 未验 |
| Composer | 多行 / 附件 / Agent 模型 / 发送停止 | 编辑草稿、文件选择增删、模型选项、发送/队列/停止 | 原生 multiline 28–150px 随内容增长，空稿整体实测 80px、内容列内侧留 14px，Return 换行；SSE 不重建输入或未变化的模型菜单；附件 picker + 移除；Agent/model/options 系统菜单；群聊显示使用成员的 Agent 与模型，模型 Memo 包含 kind，避免群自身无效菜单；空稿忙碌显示停止，非空稿进入真实 Host 队列；每 Bot 保留草稿/附件/引用 | 离线/空稿/待提交禁用发送；空闲不显示停止；固定入队发送目标 | HostFlow headless/native 多行发送、失败恢复、跨 Bot 草稿通过；真实 Pi 模型/Thinking=high 由 Host 事件确认；受控 ACP 验证输出中编辑草稿、队列/撤回/停止/审批 | 系统文件 picker 的选入/移除未自动实机测；真实模型长任务停止/排队/审批及语音尚未单独验收；对应状态机由受控 ACP 验证 |

## 3. 工作线程（Threads）与工作流（Workflows）

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Threads | 创建线程输入框 + `新建` (`ThreadsPage.tsx`) | 选择 Bot/电脑并启动新线程 | 输入描述 + `新建`（仅选中可用 Bot 时启用） | Host 离线/无 Bot 时禁用 | `nsh-02-threads.png` | 缺 Bot 选择器、文件夹分组、搜索、排序 |
| Threads | 线程列表行 / 详情操作 | 查看 transcript、停止、恢复、继续对话 | 选中行展示消息流与回复框；停止/删除带 `alert_dialog` 确认 | 运行中/离线状态按 Host 状态禁用 | `cargo test` | 缺工作树状态、附件预览与右栏联动 |
| Workflows | `刷新` / 列表行操作 (`WorkflowsView.tsx`) | 刷新、选中工作流、运行、启停、删除工作流、查看运行历史与步骤 | 左列表 + 右详情双栏骨架；已接通 `workflowRuns` 历史列表与 `workflowRun` 步骤时间线及带输入参数运行 | Host 离线或无权限时禁用 | `nsh-03-workflows.png`, `nshm` 通道 | 缺节点画布 `WorkflowCanvas`、HUD、版本恢复 |
| Workflows | `新建空白工作流` | 打开新建工作流流程 | `guarded_action_button("新建空白工作流", ...)`；在线时创建含初始 `trigger` 节点的图并调用 `createWorkflow` | Host 离线时禁用 | `nsh-03-workflows.png` | 缺图形拖拽画布 `WorkflowCanvas` |

## 4. 账户（Account）、手机配对（Phone Pairing）、Cloud / Relay

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Account | Apple / Google / GitHub 登录 | 打开系统浏览器完成 Clerk OAuth 并通过 `dev.codync.desktop.nsh://callback` 回传 | `BeginSignIn(Provider)`；未配置时渲染 `disabled_control` | 未配置禁用；等待浏览器时显示 `取消登录` | `App.test.tsx`（未配置态）、`nsh-04-account.png`（已配置未登录态） | 真实 Clerk OAuth 端到端未实机验收 |
| Account | 注册此 NSH 设备 / 刷新 / 退出并撤销 | 登记当前设备密钥 / 刷新电脑 / 撤销本地设备密钥 | `RegisterDevice` / `RefreshComputers` / `SignOut`（带确认弹窗） | 仅 `SignedIn` 显示；退出带破坏性确认 | `cargo test` | 需实机 Clerk + Keychain 验收 |
| Phone Pairing | 生成一次性配对二维码 / 清除 | 调用 Host 生成配对 URL 与 6 位短码并渲染 SVG QR；支持清除本地显示 | `PairingOffer { short_code: true }` / `confirm_clear_pairing_offer` | Host 离线时禁用（`Host 未连接，暂不能生成配对码`）；过期自动隐藏 QR | `App.test.tsx`、`nsh-05-pairing.png` | 需真实 iPhone 扫码实机验收 |
| Phone Pairing | 待批准请求（拒绝 / 仅批准手机 / 批准并加入账户） | 展示设备名、平台、6 位码、将移除的旧设备列表，二次确认后提交 Host | `confirm_pairing_decision` 带 `alert_dialog` 展示设备与移除清单 | `批准并加入当前账户` 需 `can_join && signed_in` | `cargo test` | 需真实 iPhone 配对审批验收 |
| Phone Pairing | 已授权设备 -> `撤销` | 从 Host 撤销指定已授权手机 | `paired_device_card` -> `alert_dialog` 确认后 `RevokeDevice` | 破坏性操作二次确认 | `cargo test` | 需真实设备撤销验收 |
| Cloud / Relay | 刷新 / 启用或关闭 Cloud Relay / 手机直连 | 切换 Host Cloud Relay 开关或切换 IPv4 监听范围（重启托管 Host） | `confirm_cloud_toggle` / `confirm_host_bind` | 外部 Host 禁用直连切换；直连与 Cloud 变更带确认 | `App.test.tsx`、`nsh-06-cloud-relay.png` | 需真实 Cloud Relay 互通验收 |
| Cloud / Relay | 预览并加入当前账户 | 预览将移除的本地手机后认领 Host 到账户 | `PreviewJoin` -> 二次确认 `ClaimLocalHost` | 需 `SignedIn && can_join_account` | `cargo test` | 需真实账户合并验收 |
| Cloud / Relay | 账户电脑列表 -> 连接 / 断开 | 校验证书公钥后建立 Direct/Relay 加密通道并订阅事件类型 | `ConnectDirect` / `ConnectRelay` / `Disconnect` | 公钥不匹配拒绝降级；不传输消息历史 | `App.test.tsx` | 断线补齐与远程消息同步待阶段二实现 |

## 5. Computers、Network 与 Settings 子页

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Computers | `刷新电脑与设备` (`ComputersView.tsx`) | 刷新本机 Host 与 Cloud 账户电脑 | 提交 `RefreshLocal` + `RefreshComputers` | 始终可用 | `App.test.tsx`, `nsh-07-computers.png` | 无 |
| Computers | `This Mac` 直连/配对/设备撤销 | 切换直连绑定、跳往配对二维码、撤销授权设备 | `confirm_host_bind` / `on_open_pairing` / `paired_device_card` | 外部 Host 禁用直连；撤销与直连变更带确认 | `App.test.tsx`, `nsh-07-computers.png` | 缺 `McpAccessSection` / `ResetSection` |
| Computers | `Over SSH` 添加按钮 | 打开 `SSHProfileEditor` sheet 并扫描 `~/.ssh/config` | 表单添加/删除 SSH Profile（持久化至 `nsh-ssh-profiles.json`）、`~/.ssh/config` 只读解析填入、以及 `ssh -N -L` 本地端口转发启停与健康检查 | 始终可用；未连接远端时可独立管理配置 | `App.test.tsx`, `nsh-07-computers.png` | 待补齐远端 Host 自动切换与密钥指纹确认弹窗 |
| Network | `刷新网络` (`NetworkSection.tsx`) | 调用 `networkView` 读取本机网络与成员 | `load_page("network", {})` 并渲染网络卡片 | Host 离线时禁用 | `App.test.tsx`, `nsh-08-network.png` | 缺成员规则卡片编辑 |
| Network | `创建网络` / `加入网络` / `生成邀请` / `离开网络` | 打开 `NetworkSetupSheet` 并提交 `networkCreate` / `networkJoin` / `networkInvite` / `networkLeave` | 表单输入 + Host API 接线完成，离线时通过 `guarded_action_button` 禁用 | Host 离线时禁用 | `App.test.tsx`, `nsh-08-network.png` | 缺成员角色提升/移除及恢复码弹窗 |
| Settings | 左侧栏 (`General` / `Voice chat` / `Computer access` / `Updates`) | 切换设置子页并按需向 Host 拉取状态 | `settings_tab` 切换 + `load_page("voice"/"access"/"updates")`；`General` 已接入 `nsh-prefs.json` 本地持久化（主题、语言、字号、Usage 图标样式、分组、回复通知） | 离线时子页刷新按钮禁用 | `App.test.tsx`, `nsh-09-settings.png` | 缺 `RuleSheet` 与系统 Dock/Island 开关 |

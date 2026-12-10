# Codync NSH 逐元素行为矩阵（Element Behavior Matrix）

> 基线对照：`official-electron/`（2.56.0, commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`）vs `nsh-client/src/lib.rs`。
> 本文档独立跟踪**每个交互元素**的行为、状态、权限边界、副作用与测试证据；不允许仅凭“外观存在”认定对齐，未实现功能必须明确禁用并说明原因。

## 1. 原生窗口标题区与全局导航轨（NavRail）

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| WindowBar | `Back` (`WindowBar.tsx:27`) | 回退到上一访问页面/Bot（`travel(-1)`） | **不在 NSH 显示**；按本批 UI 要求移除前进/后退按钮及仅供其使用的页面访问历史 | 无 | App headless/native 断言 `label:后退` 不存在 | 用户明确要求删除；路由改用 NavRail 与全局搜索，不能误称保留回退功能 |
| WindowBar | `Forward` (`WindowBar.tsx:28`) | 前进到下一访问页面/Bot（`travel(1)`） | **不在 NSH 显示**；与 Back 一并移除 | 无 | App headless/native 断言 `label:前进` 不存在 | 用户明确要求删除 |
| 原生窗口标题区 / NavRail | `WindowBar` 与 `NavRail` | 官方 WindowBar 含 Back/Forward/列表切换；导航轨管理主路由 | 移除可见 46px 上栏及其中 Codync/搜索/侧栏/更多标题内容；macOS 使用 NSH `TitleBarStyle::Hidden` 原生隐藏式标题栏，AppKit 标准交通灯由 `controls_offset` 下移，不绘制假按钮。全局搜索与侧栏折叠迁到导航轨顶部；Bot 详情/编辑/模板/工作线程/Trace/更早消息等菜单迁入 Bot 侧栏标题区 | 保留搜索、侧栏折叠、账户、Bot 操作原行为；Back/Forward 按明确要求删除，页面改由导航轨/搜索跳转 | `App.test.tsx` headless/native；`NormalScene.test.tsx` native 断言上栏/Back/Forward 不存在；真实隔离 Host `HostFlow.test.tsx` headless/native；进程内截图 `.nsh/visual/normal-scene-image.png` | 交通灯位置采用 NSH/macOS 原生窗口 API；进程内截图不包含 WindowServer 交通灯实拍，实际屏幕位置仍未做物理抓图；未配官方同状态图、不评分 |
| NavRail | `Bots` (`NavRail.tsx:25`) | 切到 `bots` 页；重复点击可切换列表 | `rail_nav_button("B", "Bots")`；切到 `"chat"` 并重选当前 Bot | 始终可用 | `App.test.tsx`, `UiVisual.test.tsx` | 缺未读/审批红点与重复点击折叠 |
| NavRail | `Threads` (`NavRail.tsx:26`) | 切到 `threads` 页并加载线程列表 | `rail_nav_button("T", "Threads")`；`push_page("threads")` + `load_page("threads")` | 始终可用；离线时显示 Host 提示 | `UiVisual.test.tsx` (`nsh-02-threads.png`) | 缺线程角标计数 |
| NavRail | `Workflows` (`NavRail.tsx:27`) | 按 `hello.workflows` 能力显示/隐藏；切到 `workflows` | `rail_nav_button("W", "Workflows")`；`push_page("workflows")` + `load_page("workflows")` | 始终显示 | `UiVisual.test.tsx` (`nsh-03-workflows.png`) | 需按 Host 能力 gating 显示 |
| NavRail | `Computers` (`NavRail.tsx:28`) | 切到 `SettingsView('computers')` | `rail_nav_button("C", "Computers")`；切到 `"computers"` 并刷新本地与账户电脑 | 始终可用；内部未迁移项禁用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-07-computers.png`) | 缺 SSH profile 增删改与电脑移除二次确认弹窗 |
| NavRail | `Network` (`NavRail.tsx:29`) | 切到 `SettingsView('network')` | `rail_nav_button("N", "Network")`；切到 `"network"` 并加载 `networkView` | 始终可用；离线时刷新禁用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-08-network.png`) | 缺 `NetworkSetupSheet` 创建/加入/规则编辑 |
| NavRail | `Extensions` (`NavRail.tsx:30`) | 切到 `MarketplaceView` | `rail_nav_button("E", "Extensions")`；支持 `Agents`（`hello` backends + `agentAuth` 检查 + `loginProfiles` 展示 + `credentialLogins` 管理）、`Connectors`（自定义添加及安装/移除）、`Skills`（自定义创建及安装） | 始终可用；`agentSetup` 依赖 Host PTY 实时终端（`termInput`/`termResize`/`termClose`）及 xterm 渲染，暂明确禁用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-10-extensions.png`) | 待接入 `nsh` 终端控件与 `agentSetup` PTY 流 |
| NavRail | `Usage` (`NavRail.tsx:31`) | 切到 `SettingsView('usage')` | `rail_nav_button("U", "Usage")`；切到 `"usage"` 并加载 `usage` | 始终可用；离线时显示 Host 提示 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-11-usage.png`) | 已支持用量条、`loginProfiles` 与 `services` 显示切换及 `setUsageOrder` 上下排序 |
| NavRail | `Settings` (`NavRail.tsx:58`) | 切到 `SettingsView('general')` | `rail_nav_button("⚙", "Settings")`；切到 `"settings"` | 始终可用 | `App.test.tsx`, `UiVisual.test.tsx` (`nsh-09-settings.png`) | 缺 prefs 持久化与原生语音引擎 |
| NavRail | `AccountButton` (`NavRail.tsx:67`) | 弹出账户头像菜单（登录/退出/删号） | SVG 账户图标 (`label:Account`) 切换 `account_popover` | 按 `AccountPhase` 展示已登录/未登录/未初始化入口 | `App.test.tsx` 验证弹出 `查看账户状态` | 待补齐弹窗内直接触发 OAuth/退出/删号 |

## 2. Bots 侧栏与空态 / 对话主区（ChatWindow / ChatView / Composer）

本节接续 b2cbf471，当前以 `.nsh/validation-interactions/` 为证据根目录，详见 [验收记录](nsh-native-chat-validation.md)。NSH 0.8.0、真实 Host 2.57.2；原版 2.56 只读参考与 Scout demo 并非同状态成对，不评分。本批真 Pi 原生第三轮/停止/入队撤回已通过；真实审批未触发。系统 picker/general clipboard 仍受阻，不能用确定 ACP 或测试 clipboard 替代。

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Bots 侧栏 | 新建菜单 (`ChatWindow.tsx`, `NewBotView`) | 新建 Bot / 群聊 / 导入 | 系统 `MenuButton` → Bot/群聊表单 → 真实 `createBot`；新建菜单另有模板文件导入；聊天操作菜单提供模板预填和文件导出（导入先确认草稿） | 离线禁用；名称必填；群聊必须选成员；删除有系统确认 | `HostFlow.test.tsx` headless/native 创建、群聊编辑删除、模板预填通过 | 模板 JSON 文件往返/过滤通过 Rust 回归；系统 picker 点选未自动实机验收；模板库、电脑选择器待补 |
| Bots 侧栏 | Bot 行 (`BotRow.tsx`) | 头像/活动/未读/分组；选择与搜索 | 30px 9×9 点阵头像 + 状态点 + 名称/首个非空行预览（净化标题、双星号、反引号）；54px 标题区，搜索默认收起、点击展开，收起清查询；搜索名称/Agent/分组；系统筛选全部/未读/运行/群聊/隐藏；固定与 section 分组标题；本地持久化折叠，搜索临时展开匹配项 | 失败 activity 不算运行；识别 Host 删除 tombstone | Rust 筛选/失败/删除回归测试；HostFlow 跨 Bot 草稿和分组字段通过 | HostFlow headless/native 已验折叠、搜索和持久化/重启恢复；行右键、拖拽排序、多电脑分组待补 |
| Bots 侧栏 | 电脑 / 连接 / Host 生命周期 | 刷新、启动/停止、配对、Cloud | 底部「电脑与连接」系统菜单；账户入口保留在 NavRail；完整 Host 状态在电脑页，不再以状态行挤占消息区；操作反馈用 5 秒浮层，离线禁用/引导保留 | 停止仅允许托管 Host；菜单禁用状态随在线状态更新 | `App.test.tsx` headless/native；Host 所有权单测 | Cloud、真实配对/手机互通仍未验收 |
| Chat 空态 | `.empty-detail` (`ChatWindow.tsx:502`) | 无选中 Bot 时展示角色徽标、引导语、New bot 按钮 | 展示 `c/o/d` 徽标、Host 连接提示、禁用/可用 `新建 Bot`、离线时 `启动本机 Host` | Host 离线时 `新建 Bot` 禁用 | `nsh-01-bots.png` 视觉确认 | 正常主图为 normal-scene-*.png（明确 fixture 非模型）；本批 interactions-real-* 为真实 Pi 三轮历史及停止；无同状态官方对照 |
| Chat 顶栏 | 工作线程 / Trace / Bot 操作 | 打开线程页或执行记录；编辑/模板/导出/更早历史 | 上栏移除；Bot 侧栏标题区「聊天操作」菜单保留相同 Host/API 副作用；详情面板入口并入该菜单 | 未选中 Bot 的设置/模板/导出项禁用，线程/Trace 入口仍可用；更早历史依在线状态禁用 | `App.test.tsx` 与真实隔离 Host `HostFlow.test.tsx` headless/native | 侧栏标题区集成菜单较官方 WindowBar 信息归位不同；没有同状态对照 |
| Chat 顶栏 | `详情` (`ChatView`) | 打开右侧 `DetailsPanel` | 不再显示上栏按钮；通过 Bot 侧栏标题区的「聊天操作 → 切换 Bot 详情面板」打开现有 `details_panel`（Details/Computer/Library/Memory/Settings 5 标签） | 未选中 Bot 时显示提示；未迁移子能力（Memory 文件编辑、Terminal/Browser 分屏）明确禁用 | `App.test.tsx` headless/native；隔离 Host `HostFlow` 验证菜单目标 Bot | 待补齐分屏多窗格、WorkTimeline 与 Artifact 预览 |
| Chat 顶栏 | 编辑 / 模板 (`BotEditorView`) | 编辑当前配置；作为模板新建 | 无上栏；Bot 侧栏标题区「聊天操作」系统菜单打开 Bot 设置或群聊成员表单；保留名称、说明、Agent、模型、modelOptions、目录、分组、权限等；模板白名单排除对话 ID、登录身份和运行状态 | 未选中 Bot 时禁用；保存要求在线；删除系统确认 | 隔离 Host `HostFlow.test.tsx` headless/native 创建、编辑、模板预填、删除通过 | 仍为页面表单；更多官方字段/模板库未齐；文件导入导出已实现，picker 点选未自动实机验收 |
| Chat 顶栏 | 更早历史 | 分页加载聊天历史 | 「Bot 侧栏 → 聊天操作 → 加载更早消息」调用 `load_older` | 离线/无 Bot 时禁用 | 隔离 Host `HostFlow.test.tsx` 实际调用历史分页通过 | 自动滚动顶部加载、无更多历史显式状态待补；Back/Forward 按用户要求已删除 |
| Chat 消息区 | Markdown / 附件 / 菜单 / 审批 (`ChatRows.tsx`) | 代码复制、查看附件、回复/反应与审批 | NSH 平台 clipboard 替换 pbcopy；代码独立复制；按需菜单、认证比例图片保留；群气泡按 data.author 标实际成员名 | 仅 user/agent 可回复；在线才可回复/反应；审批待处理可提交 | LocalInteractions 原生复制代码/全文；真实 Host 的 Beta 引用 author、👍 数组落盘；真 Pi 第三轮及停止通过；受控审批 yes/no 另计 | 复制仅验证测试 backend，general pasteboard 未验；Pi 未触发真实审批；系统图片保存 picker 未验 |
| Composer | 多行 / 附件 / 模型 / 发送停止 (`Composer.tsx`) | 编辑草稿、选文件、发送/入队/停止 | 原生多行和每 Bot 草稿保留；文件取消无副作用，错误/超限反馈、路径去重；群继承成员模型；UI 用 SSE sent 校正晚 HTTP ack 的旧排队状态 | 离线/空稿/待提交禁用；保持发送目标；空稿忙碌显示停止 | 真 Pi 第三轮、忙碌入队/撤回/停止；HostFlow headless/native 管理路径；CoreChat 覆盖自动队列与受控审批；文件边界单测 | 系统文件面板实操被阻断，测试宿主未暴露面板、工作台启动审批卡超时；真实模型队列自动继续/审批未验 |
| Composer 群聊 | 完整姓名提及 (`mentions.ts`, groups-and-replies.md) | Host 按 @ / replyTo 决定首轮成员，群回复在独立 lane | 点击 @Be 候选插入 @Beta；原始文本/replyTo 发送 Host，不在客户端另行分发 | 仅群聊现有成员可补全；只读 author 找不到成员时显示已移除成员 | 实际 Host + 确定 ACP：普通双人、@Beta 单人、引用 Beta 单人、@everyone 双人；个人主聊天 final 数 0 | 非真实模型多 Agent；上下键/Tab/Escape 候选交互未齐；活跃群未读等仍有差距 |

## 3. 工作线程（Threads）与工作流（Workflows）

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Threads | 创建线程 Bot/电脑选择 (`ThreadsPage.tsx::threadBots`, `ThreadStart.tsx`) | 在支持 `hello.startThread` 的在线电脑选择普通 Bot；另有明确能力控制的无 Bot 创建；群聊/内部线程不是创建目标 | 原生「新线程 Bot」菜单按在线/Host 能力筛选普通 Bot；独立表单精确 tracked `startThread(botId,text,setup:null)`。回执绑定 ID/目标 Bot/表单代次，确认成功且未改稿才清描述；选择菜单不改主聊天 Bot | 离线/能力未确认/无有效目标/空稿不提交；在途禁重复；失败保稿，Unknown 先核对列表再显式确认且不自动重发，旧确认不释放新请求 | Threads 10 项共享状态/提交契约及 Runtime 2 项受控回执；主线联合 64/75 全通过，实际日志见验收记录；旧图不代表新控件 | 实现与结构化验证通过；新控件实际原生点击/视觉待验收。跨电脑、无 Bot、创建时模型/目录/审批设置尚未对齐 |
| Threads | 搜索 / 排序 (`shared/work.ts::threadSections`, `prefs.threadsByStatus/threadsByActivity`) | 原版按 `createdAt` 或 `endedAt ?? startedAt ?? createdAt` 降序，可叠加 working/waiting/ended 状态；needsYou 独立靠前。当前官方 ThreadsPage 无列表搜索控件 | 原生搜索按已有 title/Bot 名/folder/activity/result 字段匹配；四种原生排序选项对应创建/活动及状态组合；空结果提示、清空恢复；仅投影现有 work/已加载 olderThreads，不修改选中线程 | 搜索离线仍可用；同时间用 Bot/task ID 稳定打破平局，实时 work 优先于同 ID 归档行 | 状态测试覆盖大小写/中文/多词、清空、排序时间与状态、重复归档和 selection 保持 | 搜索是本批按实际字段新增的便利功能，不声称复刻原版搜索。原生点击/视觉待验收；未增加服务端全文搜索或自动分页 |
| Threads | 文件夹/例行任务/Bot/电脑分组 (`ThreadsPage.tsx`, `shared/work.ts::threadSections`) | 原版按 `folder/ownFolder/worktree` 与 routine source 分组、可折叠；也可按 Bot/电脑或不分组 | 本批仍是平面列表；无占位分组按钮 | 不伪造文件夹/路径或修改工作目录 | 本批只读源码对应 | 待新增真实组键和折叠状态；不与搜索/排序同时重写整个页面 |
| Threads | needsYou / Answer in chat (`ThreadChat.tsx`, `work.ts::pendingCards`, `bot-store.ts::cardOf`) | 在所属 Bot 历史中按 `data.task` 找待办卡，Agent 登录卡中有 held messages 的卡优先 | 详情内「到 Bot 聊天处理」只展示精确 owner/task 的 Bot 聊天待办切片及 entry ID，最多 5 页/500 条；保持打开线程/草稿/主聊天选择。权限/选择使用精确卡片，缺失与 stale 有反馈 | 决定前再校验 Bot/task/thread/entry/option；权限复用既有 SSE 确认，Unknown 按 entry 防重，刷新/换目标不绕过；不把 needsYou 当批准凭据，不混入父 Bot 其他任务内容 | 本批 Runtime 15 / 客户端 9 项及 5 项相关回归，见 [联合记录](/Users/Henry/code/Codync/docs/nsh-native-chat-validation.md) | 实现与结构化验证通过，原生点击/视觉/本轮真实 Host 未验收；Agent 登录仅定位说明，无直接登录按钮；自由文本待办与超过 500 条历史的卡片仍有明确限制 |
| Threads | 线程详情 / rename / drop (`thread-menu.ts`, Host `renameWork/dropWork`) | 普通任务/用户线程可 rename（需当前 `hello.renameThreads` 且无 routine/request source）；`background[]` 非独立 task，群回复 lane 非 box task。Drop 移出工作列表，保留聊天，可能取消排队/回收临时目录 | Threads 详情新增原生重命名表单/保存/取消及「移出工作列表」确认；准确 `botId+taskId`，成功才改变对应实时/归档投影，不删除 Bot/聊天。停止/重试接线保持 | Rename 能力未知关闭，名称 1–80 字符合 Host 空白规则；Drop 只允许 waiting/done/failed/stopped，确认后复核目标/状态。请求 ID / 工作任务 / 编辑代次绑定；失败保稿，Unknown 防重并可只读核对，换 lane 不解除；迟到 ACK 不覆盖更新的 Host 标题 | 新增真实 Runtime API 函数 loopback 载荷/回执、取消不 dispatch、失败保持、精确成功投影、迟到结果与 Unknown 红绿测试；严格 Clippy/fmt/check 通过 | 尚未并入新包，原生点击/视觉与实际 Host 2.57.2 生命周期操作未验收；不凭旧 2.56 源码宣称 rename 可用，必须运行时能力为 true。Bot Details 旧直接移除入口仍缺原生确认，但 Runtime 已统一拦截不可移出的状态 |
| Threads Composer | 每线程草稿 / 续写 / 附件 (`Composer.tsx`, `ThreadChat.tsx`, `normalizeWork`) | 官方按 Bot/task 隔离草稿；task.talk 控制续写，talkFiles 控制附件，缺失默认 false | C 增量已精确整合；按 Bot/task/thread 保存草稿、附件与编辑代次，请求绑定真实 request ID；按钮/键盘/附件回调同守卫；迟到结果不清新稿。未知送达显示「核对线程历史」，只读历史按 lane/nonce 确认 | NotSent/Rejected 保稿且可重试；Unknown 不自动重发，改字也不能绕过该目标门闩；正确 lane/nonce 确认后解除。能力未知关闭、不删除已有附件；晚 picker 回调不跨目标 | 主线 Composer 23 项、Runtime 线程送达 3 项通过，含预检失败、丢 HTTP 回执、SSE/历史 nonce 确认；全库 Runtime 67/客户端 98，见统一验收日志 | 实现与结构化验证通过；原生点击/视觉/picker 和本轮真实 Host 未验收。草稿仅当前 App 生命周期；历史无确认时保守阻止重复发送，不新增盲重试入口 |
| Workflows | `刷新` / 列表行操作 (`WorkflowsView.tsx`) | 刷新、选中工作流、运行、启停、删除工作流、查看运行历史与步骤 | 左列表 + 右详情双栏骨架；已接通 `workflowRuns` 历史列表与 `workflowRun` 步骤时间线及带输入参数运行 | Host 离线或无权限时禁用 | `nsh-03-workflows.png`, `nshm` 通道 | 缺节点画布 `WorkflowCanvas`、HUD、版本恢复 |
| Workflows | `新建空白工作流` | 打开新建工作流流程 | `guarded_action_button("新建空白工作流", ...)`；在线时创建含初始 `trigger` 节点的图并调用 `createWorkflow` | Host 离线时禁用 | `nsh-03-workflows.png` | 缺图形拖拽画布 `WorkflowCanvas` |

## 4. 账户（Account）、手机配对（Phone Pairing）、Cloud / Relay

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Account | Apple / Google / GitHub 登录 | 打开系统浏览器完成 Clerk OAuth 并通过 `dev.codync.desktop.nsh://callback` 回传 | 开始前确认系统浏览器与独立 Keychain 写入；精确 callback origin、重复投递/边界去重；登录确认单次使用并绑定当前账户/配置 epoch；未配置时禁用 | 未配置禁用；等待浏览器时显示 `取消登录` | `account_journey` 同用户边界、取消/重放、重复开始、精确 callback 单测；App.test 隔离态 | 真实 Clerk OAuth 与 Keychain 写入仍未验收 |
| Account | 注册此 NSH 设备 / 刷新 / 退出并撤销 | 登记当前设备密钥 / 刷新电脑 / 撤销本地设备密钥 | 设备登记、退出各自明确确认；确认票据单次使用，绑定账户 actor/会话 epoch；登记回执绑定请求 ID/当前用户，未确认不推断已登记 | 仅 `SignedIn` 显示；退出和登记带确认 | `account_journey` 覆盖用户切换、边界操作、pending 操作、重放与晚登记回执；只在隔离 snapshot 单测 | 需实机 Clerk + Keychain 验收；本批没有登录/登记 |
| Phone Pairing | 生成一次性配对二维码 / 清除 | 调用 Host 生成配对 URL 与 6 位短码并渲染 SVG QR；支持清除本地显示 | `PairingOffer { short_code: true }` / `confirm_clear_pairing_offer` | Host 离线时禁用（`Host 未连接，暂不能生成配对码`）；过期自动隐藏 QR | `App.test.tsx`、`nsh-05-pairing.png` | 需真实 iPhone 扫码实机验收 |
| Phone Pairing | 待批准请求（拒绝 / 仅批准手机 / 批准并加入账户） | 每两秒刷新真实请求；展示设备、平台、核对码与移除清单，确认后提交 Host | `confirm_pairing_decision`；稳定页面投影、自动刷新不覆盖操作反馈 | `批准并加入当前账户` 需 `can_join && signed_in` | `RemotePairing.test.tsx --target macos` + 新真实隔离 Host/加密协议 peer 整合 | 非实机：真实 iPhone/账户加入仍未验收 |
| Phone Pairing | 已授权设备 -> `撤销` | 从 Host 撤销指定已授权手机 | `paired_device_card` -> `alert_dialog` 确认后 `RevokeDevice` | 破坏性操作二次确认 | `cargo test` | 需真实设备撤销验收 |
| Cloud / Relay | 刷新 / 启用或关闭 Cloud Relay / 手机直连 | 切换 Host Cloud Relay 开关或切换 IPv4 监听范围（重启托管 Host） | `confirm_cloud_toggle` / `confirm_host_bind` | 外部 Host 禁用直连切换；直连与 Cloud 变更带确认 | `App.test.tsx`、`nsh-06-cloud-relay.png` | 需真实 Cloud Relay 互通验收 |
| Cloud / Relay | 预览并加入当前账户 | 预览将移除的本地手机后认领 Host 到账户 | `PreviewJoin` -> 二次确认 `ClaimLocalHost` | 需 `SignedIn && can_join_account` | `cargo test` | 需真实账户合并验收 |
| Cloud / Relay | 账户电脑列表 -> 连接 / 断开 / 打开远程对话 | 认证电脑后从 since=0 回放 Bot/历史；全部 catch-up 后可操作；显式重连补齐 | `ConnectDirect` / `ConnectRelay` / `Disconnect` + `RemoteChat` | 按电脑/subscription/epoch 隔离；未同步/换电脑/退出/resync 禁止发送；不重放变更 | 新 mirror 6 单测、真实隔离 Direct + 私有 Relay 协议、离线 headless/native UI | 真实 Clerk/生产 Cloud/手机/登录后 connected UI 仍未验收 |
| 远程对话 | Bot 列表 / 多行输入 / 发送 / 停止 / 更早历史 | 当前电脑加密 ChannelCall history/send/stop；Bot 草稿与晚到返回分离 | 同一原生 surface 经加密 RPC；草稿/文件/编辑器按电脑与 epoch 隔离；删除墓碑也阻挡晚到设置；历史覆盖非可见 entry | 未连接发送禁用；未确认结果不重发；退出清内存 | `RemoteAccess` headless/native；`RemoteFeatures` 真隔离 Host/加密/native 组件/确定 ACP；见新专项记录 | 附件/审批/模型及回复/反应/共享文件/队列已做隔离 native；真实账号/手机/生产 Relay、跨真实 Agent 未验收 |

| 远程附件 | 添加 / 移除 / 加密上传读取 / 内联预览 / 另存为 | 384 KiB 分块、UUID、最终回执与下载一致性校验；20 MiB/文件、各侧 40 MiB 预算 | `remote_transfer` + `remote_actions`；内存图片/文本；保存路径由系统面板选定 | 未确认上传需明确新 UUID 重传，断线/重同步不重放；移除不冒称清理服务器孤立文件 | Native 实际 9 次成功 upload（含丢回执注入后明确重传）、4 readUpload、两文件逐字节相等和内联图 | 系统 picker/另存为未验；Agent readFile 见下行，工件未迁移 |
| 远程审批 | 允许 / 拒绝 | 仅采用服务端 permission options 的 optionId | 等回执时禁重复；结束卡折叠；不执行卡内命令 | 校验电脑/Bot/entry/epoch/pending | Native 确定 ACP：真实 Host yes/no 与 Agent 结果；不是实际模型审批 | 真实模型审批/系统授权仍未验 |
| 远程运行设置 | Agent / 模型 / Thinking | 原生能力菜单；未安装禁用、登录状态如实显示；高级模型 ID/JSON | 已审核版本开启；表单绑定原 Bot/epoch；仅 Host 保存回执不等于 Agent 接受 | pending 禁重复；群/线程单一 Agent 菜单禁用；未知扩展不猜测 | Native qa-large + thinking high 经确定 ACP 回报生效；15 条新增边界/状态单测 | 模型目录填充、跨真实 Agent、真实模型/手机仍未验；[证据与复现](nsh-remote-features-validation.md) |
| 远程回复/引用 | 消息原生菜单 → 回复 / 手工填写选段 / 取消 | send 只带 replyTo/replyPart；Host 生成最终引用 | 静态原生输入保持焦点；按目标/epoch 校验、晚回执不清新引用 | 同一 Bot user/final agent；4000 UTF-8 bytes；重连重选 | 真 Host canonical quote + 确定 ACP 引用说明，native 输入完整性通过 | 系统原生选区捕获、引用跳转未做；[本批证据](nsh-remote-conversation-validation.md) |
| 远程反应 | 六种原生菜单快捷反应 / 自己的 chip 移除 | react 返回 canonical entry；Agent author 只读 | entry 共用 pending key，无乐观 toggle、不重放未知结果 | 连接/版本/归属与 epoch 门控；断线只读 | native on/off；Host 写成功丢 ack 后重连仍有 👍；react 总数恰为 3 | 非真实模型/手机；完整 emoji picker 未迁移 |
| Agent 共享文件 | final agent data.files → 预览 / 下载 / 另存为 | 加密 readFile；384 KiB；大小/块长/SHA-256 完整核验 | 电脑/Bot/entry/file 作用域；与 upload ID 隔离；incoming 40 MiB 共享预算 | 未核验不得预览保存；metadata 变更拒绝旧缓存；断线不续传 | 实际 MCP send_file 发布 PNG/900000-byte bin；4 readFile；native SHA/逐字节一致；坏 hash/预算单测 | 不是工件；系统保存 panel/真实手机未验 |
| 远程队列专用操作 | queued tray → 撤回排队 / 立即处理 | unqueue / steer，不推测 busy，不乐观移除 | 同一 entry 相反动作共用 pending；{} 后等真实事件并禁重复 | 普通 Bot；群/线程专用动作禁用；断线不重放 | Host SSE cancelled/removed；撤回未进 ACP；立即处理确有回复；各调用 1 次 | 普通 ACP 的 steer 可中断当前 turn；不是模型原生 live steering |

## 5. Computers、Network 与 Settings 子页

| 页面/区域 | 官方元素与源文件 | 官方触发行为与副作用 | NSH 控件与当前实现 | 权限 / 禁用 / 确认保护 | 测试与验证证据 | 差距 / 下一步 |
|---|---|---|---|---|---|---|
| Computers | `刷新电脑与设备` (`ComputersView.tsx`) | 刷新本机 Host 与 Cloud 账户电脑 | 提交 `RefreshLocal` + `RefreshComputers` | 始终可用 | `App.test.tsx`, `nsh-07-computers.png` | 无 |
| Computers | `This Mac` 直连/配对/设备撤销 | 切换直连绑定、跳往配对二维码、撤销授权设备 | `confirm_host_bind` / `on_open_pairing` / `paired_device_card` | 外部 Host 禁用直连；撤销与直连变更带确认 | `App.test.tsx`, `nsh-07-computers.png` | 缺 `McpAccessSection` / `ResetSection` |
| Computers | `Over SSH` 添加按钮 | 打开 `SSHProfileEditor` sheet 并扫描 `~/.ssh/config` | 表单添加/删除 SSH Profile（持久化至 `nsh-ssh-profiles.json`）、`~/.ssh/config` 只读解析填入、以及 `ssh -N -L` 本地端口转发启停与健康检查 | 始终可用；未连接远端时可独立管理配置 | `App.test.tsx`, `nsh-07-computers.png` | 待补齐远端 Host 自动切换与密钥指纹确认弹窗 |
| Network | `刷新网络` (`NetworkSection.tsx`) | 调用 `networkView` 读取本机网络与成员 | `load_page("network", {})` 并渲染网络卡片 | Host 离线时禁用 | `App.test.tsx`, `nsh-08-network.png` | 缺成员规则卡片编辑 |
| Network | `创建网络` / `加入网络` / `生成邀请` / `离开网络` | 打开 `NetworkSetupSheet` 并提交 `networkCreate` / `networkJoin` / `networkInvite` / `networkLeave` | 表单输入 + Host API 接线完成，离线时通过 `guarded_action_button` 禁用 | Host 离线时禁用 | `App.test.tsx`, `nsh-08-network.png` | 缺成员角色提升/移除及恢复码弹窗 |
| Settings | 左侧栏 (`General` / `Voice chat` / `Computer access` / `Updates`) | 切换设置子页并按需向 Host 拉取状态 | `settings_tab` 切换 + `load_page("voice"/"access"/"updates")`；`General` 已接入 `nsh-prefs.json` 本地持久化（主题、语言、字号、Usage 图标样式、分组、回复通知） | 离线时子页刷新按钮禁用 | `App.test.tsx`, `nsh-09-settings.png` | 缺 `RuleSheet` 与系统 Dock/Island 开关 |

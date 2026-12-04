# Bot / 聊天原生界面：本轮结构修正与检查记录

本轮从 `nsh-rewrite` 已推送的 `1408445` 继续。此前 UI 里程碑没有通过用户视觉验收；本记录描述新改动和本轮重跑结果，不沿用旧预览或旧的三轮模型成功报告。未恢复旧失败任务、创建并行修改线程、修改全局模型/账户/代理或远端配置；`official-electron/` 和 `nshm/` 未修改。

## 版本与只读依据

- 项目和 CLI 仍锁定 **NSH 0.8.0**，没有盲目升级。
- 官方 desktop 源码 **2.56.0**，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`；隔离运行的 `/opt/homebrew/bin/codync-host` 为 **2.57.2**。
- 官方依据：`docs/guides/desktop-styles.md`；`renderer/views/WindowBar.tsx`、`NavRail.tsx`、`ChatWindow.tsx`、`BotRow.tsx`；`views/chat/ChatView.tsx`、`Composer.tsx`、`ChatRows.tsx` 及对应 CSS；`components/Avatar.tsx`、`lib/dot-grid.ts`。
- 保留上批模板白名单、JSON 文件导入/导出和本地分组折叠，不重复声称为本轮新增。模板排除会话身份、登录配置、运行状态和群成员的本机 ID，导入先确认草稿。

## 实际改动与量测

- 聊天内部第二个标题栏移入跨窗口的单层 46px 工具栏；前后退、侧栏、全局搜索、Bot 名称/头像、详情和操作菜单各有真实行为。历史分页、线程、Trace、编辑、模板导出均保留在菜单内。
- 导航轨 64px，图标按钮 40px；去掉单独灰色按钮块、emoji 账户头像和错误的太阳设置图标。侧栏 264px，标题区 54px；搜索默认收起，收起时清除查询；新建/筛选保留原生菜单。30px 9×9 点阵头像取代首字母色块，名称 13px、真实消息/状态预览 12px。
- 消息与输入共用 820px 内容列，用户在右、助手在左，正文最大约 80%；消息菜单移到气泡外，悬停显示，不再常驻占用气泡文字宽度。保留复制、回复、反应、队列撤回和框架的代码块独立复制。
- 图片附件脱离文字灰气泡，读取真实尺寸、保持比例，最大 320×220px，不放大小图；新增尺寸回归。图片异步加载和输入区增长时，仅在用户仍跟随尾部的情况下滚动到末尾。
- Composer 空输入 28px、最多 150px，整体空稿实测 80px；附件左侧，模型菜单靠右，发送/停止使用圆形 SVG 按钮。群聊明确使用成员的 Agent/模型，模型 Memo 纳入 `kind`，不提供群自身无效菜单；HostFlow 新增该行为回归。
- 删除常驻 Host 底部状态行。操作反馈为可关闭的 5 秒浮层，不挤占聊天高度；离线禁用、连接菜单、空态引导保留。

`NormalScene.test.tsx` 的最终原生量测（1200×800 逻辑点，浅色）：

| 元素 | x / y | 宽 × 高 |
|---|---|---|
| 工具栏 | 0 / 0 | 1200 × 46 |
| 导航轨 | 0 / 46 | 64 × 754 |
| Bot 列表 | 64 / 46 | 264 × 746 |
| 消息区域 | 350 / 46 | 820 × 644 |
| 空稿 Composer | 364 / 698 | 792 × 80 |
| 原生文本输入 | 375 / 709 | 770 × 28 |
| 640×400 图片预览 | 834 / 430 | 320 × 200，未裁剪 |

## 隔离与真实模型阻断

普通构建、检查、测试、打包和启动均经 `tools/isolated-nsh.py`，在 `.nsh/validation-native/home-*` 使用临时 HOME/CODYNC_HOME、独立 XDG 和随机 loopback 端口，禁用 Cloud/账户 bootstrap，保留真实 RUSTUP_HOME/CARGO_HOME 供构建。所有测试 Host 显式绑定 `127.0.0.1`。

真实 Pi 探针按既有授权只读 provider/model 配置，创建独立临时 HOME；凭据只进入临时 Host/Agent 子进程环境，配置文件只写环境变量名，UI 子进程不携带该凭据变量。源 `models.json` 前后哈希相同（`sourceUnchanged:true`），未复制生产会话/账户，未给生产 Bot 发消息。所有自建 Host、Bot、参考 HTTP/WebKit 和启动烟测进程均已清理。

**本轮真实 Pi 完整流程未通过，未重试。** 前两轮通过官方 Host 连续得到 `NSH_PI_HOST_OK`、依赖前文的 `NSH_PI_HOST_OK SECOND`，分别用时 64.87s、45.82s；SSE 记录 5 次 partial，目录 24 个模型。原生界面选择模型和 Thinking=high 的配置由 Host 事件确认，但第三轮收到 `rate_limit_exceeded: Upstream rate limit exceeded, please retry later`，未得到 `NSH_NATIVE_REAL_REPLY`。UI 测试退出 1，驱动退出 2；不能借用上批第三轮成功截图/结论来补齐。

本轮脱敏副本：`.nsh/validation-visual/real-pi-report.json`、`real-pi-events.json`、`real-pi-driver.log`。原始探针仍输出到 `validation-core/pi-host-*`，本轮报告为 `success:false`。真实模型长任务停止、排队、审批和群聊多 Agent 回复也未验收。

## 分开计算的其他证据

1. **正常视觉 fixture：通过，非模型。** `tools/visual-chat-qa.py` 使用真实隔离官方 Host、受控 ACP 和真实 chat MCP 写入三轮中英混排，包含短/长用户消息、助手 Markdown、Rust 代码和 640×400 海边插画。侧栏明确标注“视觉验收 · fixture · 非模型”；检查默认高度、四行增长/清空回落、搜索开合、图片比例/未裁剪，并打开截图人工查看。主报告为 `validation-visual/report.json`。
2. **受控 ACP 状态机：通过，非模型。** 最终源码重跑 `tools/controlled-chat-qa.py`：原生流式增量/Trace、输出中编辑草稿、入队/撤回、真实 `session/cancel`、队列自动继续、审批 yes/no。fixture 不执行审批所示命令。`validation-core/controlled-chat-report.json` 与 wire 保留协议证据；本轮驱动日志在 `validation-visual/controlled-flow-driver.log`。
3. **真实 Host 管理/附件/失败恢复：通过，非成功聊天模型。** `tools/native-host-qa.py` 的 `/usr/bin/false` 仅验证失败恢复；Bot/群聊新建、成员/名称/分组编辑、模板预填、删除、草稿、引用 ID、历史入口、认证附件字节/预览、分组折叠/搜索/跨启动恢复均 headless/native 通过。新增群聊继承成员模型的回归也通过。证据为 `validation-visual/host-flow-driver.log` 与 `validation-native/host-fixture.json`。该流程的图改名为 `protocol-fixture-attachment.png`，不作为正常聊天主图。

## 必需检查和新包

最终检查以 `.nsh/validation-visual/final-checks.json` 为准，记录了最终 `lib.rs` 哈希；早期中间失败记录不代表最终通过，也不删除隐藏。

| 命令/流程 | 本轮结果 | `validation-visual/` 日志/报告 |
|---|---|---|
| `cargo fmt --all -- --check` | 通过；写入式 rustfmt 仅修改目标 Rust 文件、skip_children | `fmt.log` |
| `cargo check --workspace` | 通过 | `check.log` |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 | `clippy.log` |
| `cargo test --workspace` | **39 passed、0 failed、3 ignored** | `test.log` |
| `nsh check nsh-client` | 通过 | `nsh-check.log` |
| `nsh test nsh-client/App.test.tsx` | headless **6/6** | `app-headless.log` |
| 上项 `--target macos` | native **6/6** | `app-native.log` |
| `nsh test nsh-client/UiVisual.test.tsx --target macos` | **1/1**，11 个主路由 | `visual-routes.log` |
| `NormalScene.test.tsx --target macos` 经隔离视觉驱动 | **1/1** | `native-test.log`、`visual-driver.log` |
| `HostFlow.test.tsx` 经隔离 Host 驱动 | headless **1/1**、native **1/1** | `host-flow-driver.log` |
| `CoreChat.test.tsx` 经受控 ACP 驱动 | native **1/1** | `controlled-flow-driver.log` |
| `python3 tools/pi-agent-probe.py --host --ui` | **未通过**：两轮成功，第三轮限流，无重试 | `real-pi-driver.log`、`real-pi-report.json` |
| 隔离官方静态 demo 参考 | 成功选中 Scout 并校验正文；**非配对、非 Electron 包图** | `official-story-reference.json`、`official-dom.json` |
| `nsh package nsh-client --target macos --arch arm64 --out .nsh/out-visual-chat` | 成功；SDK runner 摘要提示 1 条未展开 warning | `package.log` |
| `codesign --verify --deep --strict --verbose=2` | 通过，确认 ad hoc | `codesign.log`、`codesign-details.log` |
| 最终新包隔离离线启动 | 存活 6 秒后结束，源码哈希匹配最终检查 | `package-report.json`、`packaged-launch.log` |

3 个 ignored 为既有显式 opt-in 的全接口绑定、Direct 配对加密 E2E、私有 Relay E2E，未运行，不计通过。NSH native 日志还提示平台不支持 Tokens 和 WindowServer 图为空；图片为进程内原生渲染，不能称作系统屏幕抓图。SDK runner 的 warning 摘要未展开，不代表项目 clippy 检查失败。

本轮新包：`/Users/Henry/code/Codync/.nsh/out-visual-chat/Codync NSH.app`。

arm64 可执行文件 SHA-256：`162bc22def5d4eaa4c66a6c4dcdb1a8754fb4ad58b38316668d3f7723705aa7f`。`package-report.json` 记录构建输入哈希、严格签名校验、ad hoc、隔离 HOME 与停止状态。此包不是旧 `out-preview`、`out-native-chat` 或 `out-core-chat`；启动烟测不是独立安装包联网模型 E2E。没有 Developer ID、公证或安装升级验收。

## 新截图与官方参考的边界

均位于 `/Users/Henry/code/Codync/`，已实际打开查看：

- `.nsh/visual/normal-scene-typography.png`：正常多轮中英文/Markdown/代码，fixture 非模型。
- `.nsh/visual/normal-scene-image.png`：完整 320×200 图片及末尾助手消息，默认紧凑输入区。
- `.nsh/visual/normal-scene-multiline.png`：四行输入增长，非填充剩余高度。
- `.nsh/visual/official-demo-story-top.png`、`official-demo-story-bottom.png`：官方 2.56 静态 demo 自带 Scout 正常故事，浅色、1200×800，隔离非持久 WKWebView；不是官方 Electron 应用窗口。runner 实际点击 Scout，校验 WindowBar 选中名和聊天正文，并结束过渡动画后抓图，避免仅凭侧栏出现 weeklyTotals 就误认为已选中。
- `.nsh/visual/core-real-chat-compact.png`、`core-real-composer-grown.png`：本轮真实 Pi 前两轮历史及输入增长。**`core-real-chat-reply.png` 是旧第三轮成功图，不能作为本轮成果。**
- `.nsh/visual/core-controlled-approval.png` 等：本轮受控审批/流式状态。`native-chat-connected.png` 也不作本轮正常主图。

最初尝试让官方 2.56 预构建连接同一隔离 Host，被 Host 最低客户端 **2.57.0** 门槛阻断，未伪造版本绕过；证据为 `paired-attempt-official-dom.json`。Ardia 在临时 HOME 缺少自己的 profile 并拒绝 unsafe_path，未借用用户真实浏览器配置，才用非持久 WKWebView 取不同对话的参考。没有修改官方源码或干预生产官方进程。

图像和源码证实本轮修复了双层标题、过高空输入区、字母色块头像、消息常驻操作和 Host 底栏；但不是严格同对话配对，不能给 90%/100% 相似度或宣布用户 UI 验收通过。仍有字体细节、静态头像与官方动态/Agent 标记、侧栏预览的 Markdown 标记净化、时间/日期分隔、多电脑 roster、原生菜单外观、语音等差异。

## 尚未验收

- 模型服务恢复后的原生第三轮回复；真实模型的长任务取消、排队、审批和多 Agent 群聊/@路由。
- 模板/附件系统 picker 的实际点选、系统剪贴板读取、原生文件拖放；现有文件读写和协议测试不能代替它们。
- 完整 Bot 编辑字段/模板库、行右键/拖拽排序、全部 Entry 类型、大历史压力测试、多电脑完整行为。
- 真实 Clerk/Keychain、iPhone 配对、Cloud/Relay/手机消息、Developer ID/公证/安装升级。Workflows、SSH 等外围模块本轮未扩展。

# Bot / 聊天原生界面：本批交付与验收

本批接续 `nsh-rewrite` 已推送的 `25ea338`，是在 `592ac6c` 之后第一批原生 UI 成果上继续完善；下列新产物和成功模型证据均为本批重新生成。没有恢复旧失败任务、启动其他修改线程、修改 `official-electron/`、全局模型/认证/代理或远端配置。

## 版本与只读依据

- NSH 锁定版本和实际 CLI 均为 **0.8.0**，没有盲目升级。
- 官方只读源码 desktop **2.56.0**，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`；实际隔离 `/opt/homebrew/bin/codync-host` 为 **2.57.2**，没有将二者混为同一版本。
- 布局/消息依据：`views/WindowBar.tsx`、`NavRail.tsx`、`ChatWindow.tsx`、`BotRow.tsx`、`views/chat/ChatView.tsx`、`Composer.tsx` 和消息/附件组件。
- 模板依据：`renderer/lib/bot-template.ts`、`views/bots/BotTemplateView.tsx`、`shared/models.ts::BotDraft/draftOf`。JSON 排除对话 ID、登录身份、fallback/线程 Agent、网络可达配置、固定/隐藏及运行状态；保留 `maxThreads:null`；托管工作目录导出为空，避免复用原会话目录。导入为待确认草稿，不直接创建 Bot。群聊不导出本机成员 ID。
- 分组折叠依据：`store/computer-roster.ts`、`lib/prefs.ts::collapsedRosterSections`，属于设备本地偏好，不更新 Host/Bot 配置。

## 本批实际改动

- 聊天顶栏合并导航/侧栏与 Bot 标题；搜索归入导航轨；正常在线不再常驻 Host 状态条，操作反馈短时显示。
- 用户消息右对齐、Agent 左对齐，菜单置于气泡角落；紧凑头像与真实最新消息预览，无消息时显示“尚无消息”。保留已实现的代码独立复制和认证图片内联预览。
- 原生多行 Composer 从 36px 按内容增长至 164px，空引用/附件区不占位；近底部自动跟随并去重提交已读。原生 Agent/模型菜单只随必要配置和目录变化重建，避免 SSE 更新时重建输入框、丢失菜单选择或草稿。
- 模型目录异步读取，加载前清空旧目录且核对返回结果的当前 backend/loginProfile，避免阻塞发送/停止以及跨 Bot 结果竞态；模型名称与 Thinking 默认勾选来自实际目录。
- Trace 抽屉获得真实可见宽度，独立保留流式增量和工具文本，最终聊天仍按官方 final 消息过滤；历史、实时增量、删除清理和分页游标分开处理。撤回排队消息同步移除气泡；停止成功清理响应状态，避免持续显示忙碌。
- 增加原生打开/保存文件对话框的模板导入/导出，官方兼容设置白名单、结构/大小校验及错误反馈。现有本机模板预填同样排除登录身份。
- 分组标题可折叠/展开，写入隔离时的 `CODYNC_HOME/nsh-prefs.json`；搜索暂时显示匹配的折叠组条目，清空搜索恢复原状态。新建 Bot 也可填写分组。

## 隔离和凭据边界

构建与普通运行/测试通过 `tools/isolated-nsh.py`，在 `.nsh/validation-native/home-*` 创建临时 HOME/CODYNC_HOME、随机 loopback 端口与独立 XDG 目录，禁用 Cloud/账户 bootstrap，保留真实 RUSTUP_HOME/CARGO_HOME 作为构建输入。Host 均显式指定 `--bind 127.0.0.1 --port <临时端口>`。

`tools/pi-agent-probe.py` 按授权只读现有 Pi provider/model 配置，将凭据只放在临时 Host/Agent 的子进程环境。临时模型文件只写环境变量名，UI 进程移除该凭据变量；日志和报告脱敏，源配置前后哈希相同。只复制公开 pi-acp registry 元数据，不复制真实会话或账户数据。测试 Bot 全部位于临时 Host，收尾通过 API 删除，并结束自建进程。没有向生产 Host/Bot 发消息。另一个已安装 Agent 的认证探测失败，没有绕过受管 hook 或继续重试，最终使用已配置的 Pi 完成真实模型验收。

## 三类证据分别计算

证据根目录：`/Users/Henry/code/Codync/.nsh/validation-core/`。

1. **真实模型 + 官方 Host + 原生 NSH：通过。** `python3 tools/pi-agent-probe.py --host --ui` 完成真实首轮 `NSH_PI_HOST_OK`、依赖前文的第二轮 `NSH_PI_HOST_OK SECOND`，并在 macOS 原生界面选择实际模型、Thinking=high，再发送并收到第三轮 `NSH_NATIVE_REAL_REPLY`。实际目录 24 模型，SSE 记录 6 次 partial agent 更新；Host 事件确认选择的模型与 `modelOptions.thought_level=high` 持久化。`pi-host-report.json` 为 `success:true`、`sourceUnchanged:true`，`pi-host-events.json` 保存脱敏事件。早先菜单生命周期失败的运行不是成功证据，修复后重新运行至通过。
2. **受控 ACP fixture + 官方 Host + 原生 NSH：通过，非真实模型。** `python3 tools/isolated-nsh.py python3 tools/controlled-chat-qa.py` 验证增量 Trace、输出中继续编辑草稿、排队/撤回、实际 `session/cancel`、队列自动继续，以及审批允许/拒绝。fixture 不执行审批所示命令。`controlled-chat-report.json` 明确 `realModel:false`、`success:true`；`controlled-acp-wire.jsonl` 为 ACP 线路证据。它验证状态机，不能冒充真实模型的审批或停止。
3. **真实 Host 管理/附件与失败恢复：通过，非成功聊天模型。** `tools/native-host-qa.py` 的 `/usr/bin/false` 仅验证失败恢复，以及 Bot/群聊创建、成员/改名/删除、模板预填、分组字段往返、认证图片预览、引用消息 ID 落盘和附件字节一致。新增折叠、搜索临时展开、清空恢复及持久化检查，headless/native 均通过；第二次 native 启动恢复前一次折叠状态。证据为 `hostflow-final.log` 和 `.nsh/validation-native/host-fixture.json`，后者两项 `persistedRosterFold` 均包含“对话”。

## 必需检查

以下均通过；完整日志位于证据根目录，普通命令均经隔离包装器执行。

| 命令 | 结果 | 日志 |
|---|---|---|
| `cargo fmt --all -- --check` | 通过；写入式 rustfmt 只作用于本批修改的 Rust 文件 | `fmt-final.log` |
| `cargo check --workspace` | 通过 | `check-final.log` |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 | `clippy-final.log` |
| `cargo test --workspace` | **38 passed，0 failed，3 ignored**；新增模板文件/过滤与 Trace/撤回回归 | `test-final.log`、`required-rust-checks.json` |
| `nsh check nsh-client` | 通过 | `nsh-check-final.log` |
| `nsh test nsh-client/App.test.tsx` | 6/6 | `app-headless-final.log` |
| 上项 `--target macos` | 6/6 | `app-native-final.log` |
| `nsh test nsh-client/UiVisual.test.tsx --target macos` | 1/1，11 个主路由 | `visual-native-final.log` |
| 真实 Pi 原生流程 | 1/1；三轮真实回复与模型/Thinking 持久化 | `real-native-progress.log`、`pi-host-report.json` |
| 受控 ACP 原生流程 | 1/1；流式/草稿/排队/撤回/停止/审批 | `controlled-final.log`、`controlled-chat-report.json` |
| 官方 Host 管理/附件流程 | headless 1/1、native 1/1 | `hostflow-final.log` |
| `nsh package nsh-client --target macos --arch arm64 --out .nsh/out-core-chat` | 成功生成新包 | `package-final.log`、`package-report.json` |
| `codesign --verify --deep --strict --verbose=2 ...` | 通过；ad hoc，无 Developer ID/公证 | `codesign-final.log` |
| 新包隔离离线启动 | 正常存活 6 秒，随后结束；不是独立安装包联网模型 E2E | `packaged-launch.json` |

3 个 ignored 是原有显式 opt-in 的全接口绑定、Direct 配对加密 E2E、私有 Relay E2E，未运行，不计入通过。托管构建入口审批卡超时且未启动进程，之后改为有时限的前台命令完成打包/签名/隔离启动，未遗留该后台任务。

## 本批新包与已查看的截图

新包：`/Users/Henry/code/Codync/.nsh/out-core-chat/Codync NSH.app`。它与旧 `out-preview`、上一批 `out-native-chat` 不同，arm64 可执行文件 SHA-256 为 `69042de885552c7700cd711967d26cae42f683d31498ae5a90160d835136b244`。

- `.nsh/visual/core-real-chat-compact.png`、`core-real-composer-grown.png`：真实模型历史和四行 Composer 增长。
- `.nsh/visual/core-real-chat-reply.png`：第三轮真实回复与最新消息侧栏预览。
- `.nsh/visual/core-controlled-trace-open.png`、`core-controlled-stream.png`：Trace 增量与输出中保留草稿。
- `.nsh/visual/core-controlled-approval.png`、`core-controlled-complete.png`：审批与完成态。
- `.nsh/visual/native-fold-restored.png`、`native-roster-folded.png`：原生分组折叠/重启恢复；`native-bot-settings.png` 为真实字段保存。

以上文件均位于 `/Users/Henry/code/Codync/`。NSH 日志提示 WindowServer 图片为空，截图为进程内 macOS 原生渲染，不能称为系统屏幕抓图。没有有效同状态官方配对图，不报告相似度百分比或“100% 完成”。

## 仍未验收或未齐

- 真实模型的长任务取消、排队和审批允许/拒绝尚未单独重跑；目前对应完整 UI 状态机由受控 ACP 验证。
- 模板读写/过滤/异常已通过 Rust 文件回归；系统模板文件 picker 的实际点选、系统剪贴板、附件 picker 选入/移除尚未自动实机验收。
- 群聊创建/成员编辑/改名/删除已通过；多 Agent 真正顺序回复、@成员路由未做有凭据验收。
- 行右键/拖拽排序、完整官方编辑字段/模板库、多电脑 roster、全部 Entry 类型与大历史压力测试仍有差距。
- 真实 Clerk/Keychain/iPhone 配对、Cloud/Relay/手机消息、Developer ID 公证和安装升级未验收。Workflows/SSH 等外围模块本批没有扩展。

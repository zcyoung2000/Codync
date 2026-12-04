# Bot / 聊天原生界面：本轮交付与验收

本轮接替旧限流会话，从 `nsh-rewrite` 的 `592ac6c` 开始。旧任务没有恢复，没有启动其他修改线程；`official-electron/` 保持只读，未修改全局模型、账户、代理或远端配置。代码直接修改于当前工作目录。

## 版本和源码依据

- 项目锁定和实际 CLI：NSH **0.8.0**，未盲目升级。
- 官方只读源码：`official-electron/` desktop **2.56.0**，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。
- 实际隔离 Host：`/opt/homebrew/bin/codync-host`（已安装 Codync 的 Host），`hello.version` 为 **2.57.2**。
- 主要对照：`views/WindowBar.tsx`、`NavRail.tsx`、`ChatWindow.tsx`、`BotRow.tsx`、`views/chat/ChatView.tsx`、`Composer.tsx`、消息/附件组件及 CSS；回复协议按 `renderer/client/host-client.ts` 和 `host/src/api/bots.rs` 核对，引用资格按 `shared/models.ts::isReplyable/quoteOf` 核对。
- 2.57.2 不再回传 legacy `permission` 字段，烟测仍严格验证实际存在的 `mode` 和其他编辑字段，不用固定旧版本号冒充兼容验证。

## 实际改动

- Bot 侧栏：紧凑头像/状态点、名称、活动预览、搜索、系统新建/筛选菜单、固定/自定义 section 标题；Host、配对、Cloud 入口收进底部连接菜单，账户仍在导航轨。
- 聊天顶栏：Bot 名称、详情和系统操作菜单；编辑、模板预填、Trace、线程、历史分页可达。
- 消息：取消重复 Bot 标签和常驻大按钮/表情阵列，使用按需菜单；支持复制消息、引用、反应。Markdown 代码块使用框架内置的独立复制动作；图片附件认证下载后内联显示。
- Composer：原生多行输入，Return 换行，附件选择/移除，本地图片缩略图，Agent/模型/模型选项菜单，发送/停止和既有队列逻辑，每 Bot 草稿、附件和引用状态。
- Bot 管理：原生菜单驱动创建表单，群聊成员选择、创建/编辑/删除，配置白名单模板预填，模型选项 JSON，分组等字段保存。
- 修复实际可用性缺陷：离线菜单状态不更新、输入时重建表单/Composer、失败 activity 被误判为忙碌、回复发送对象而不是 Host 要求的消息 ID、删除 tombstone 未从侧栏移除。发送在入队时固定 Bot 目标，避免命令执行时重新读取选中项。
- 必要的 `nshm/` 修改仅限上述 Host 协议、模型目录、图片认证读取和状态适配；未改 Host 业务逻辑。

## 隔离与真实 Host 证据

所有构建/运行/测试命令通过 `tools/isolated-nsh.py`，创建项目 `.nsh/validation-native/home-*` 下的临时 `HOME` 和 `CODYNC_HOME`，随机 loopback 端口，禁用账户 bootstrap，移除相关凭据环境变量；保留真实 `RUSTUP_HOME`/`CARGO_HOME` 作为构建输入。没有向用户生产 Host/Bot 发测试消息。

`tools/native-host-qa.py` 启动真实官方 Host，使用自定义 `/usr/bin/false` Agent：这是刻意无模型响应的失败状态验证，**没有成功模型回复，不能称为完整模型 E2E**。测试结束通过官方 API 清理 Bot 并停止进程。

证据目录绝对路径：`/Users/Henry/code/Codync/.nsh/validation-native/`。

- `hostflow-native-final.log`：同一隔离 Host 下，Headless 1/1 与 macOS native 1/1 通过。
- `host-fixture.json`：实际 Host 版本、隔离 HOME、两个 UI 运行退出码 0、最终 history 中两条 UI 引用消息均有 Host 构造的 `replyTo.id`、图片下载字节一致、收尾清理成功。最终剩余隔离默认 Bot 和主测试 Bot 共 2 个，均由 API 删除。
- `official-host.log`：本次真实 Host 进程日志。
- `HostFlow.test.tsx`：选择 Bot → 图片附件认证预览 → 引用/多行发送 → 历史分页入口 → 模型菜单 → 跨 Bot 草稿恢复 → 新建 custom Bot → 群聊成员选择/创建/改名/删除 → 模板预填 → Bot 名称/说明/分组保存并重新读取 → 删除。
- NSH 0.8 native 测试驱动菜单选择会先触发动作再结束 AppKit menu tracking，测试在菜单选择后发送 Escape 收尾。该步骤是驱动同步措施，没有替换产品的真实菜单动作。

## 检查结果

以下命令均在隔离环境执行；日志保留在上述证据目录：

| 命令 | 结果 | 日志 |
|---|---|---|
| `cargo fmt --all -- --check` | 通过；仅对本轮 Rust 文件做定向 rustfmt，没有 workspace 写入式格式化 | `fmt-final.log` |
| `cargo check --workspace` | 通过 | `check-final.log` |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过；已修复发现的 redundant closure | `clippy-final.log` |
| `cargo test --workspace` | 35 passed，0 failed，3 ignored | `test-final.log` |
| `nsh check nsh-client` | 通过 | `nsh-check-final.log` |
| `nsh test nsh-client/App.test.tsx` | 6/6 通过 | `app-headless-final.log` |
| `nsh test nsh-client/App.test.tsx --target macos` | 6/6 通过 | `app-native-final.log` |
| `nsh test nsh-client/UiVisual.test.tsx --target macos` | 1/1 通过，采集 11 个主路由 | `visual-native-final.log` |
| `python3 tools/native-host-qa.py` | Headless 1/1、macOS 1/1，真实 Host API 后置断言通过 | `hostflow-native-final.log`、`host-fixture.json` |
| `nsh package nsh-client --target macos --arch arm64 --out .nsh/out-native-chat` | 成功生成新包；最后一次父命令在 180 秒超时，runner 随后在 3m0s 完成，已核对无残留构建进程并重新验证最终产物 | `package-final.log`、`final-command-results.json` |
| `codesign --verify --deep --strict --verbose=2 ...` | 通过，ad hoc 签名，无 Developer ID / 公证声明 | `codesign-final.log` |
| 隔离启动新 `.app` | 进程正常存活，随后停止，未留下本轮后台服务 | `packaged-launch.json` |

3 个 ignored 项是既有显式 opt-in 的全接口绑定、Direct 配对加密 E2E、私有 Relay E2E；本轮未运行，不算通过。没有运行真实 Clerk/Keychain/iPhone 配对、Cloud/Relay 和手机消息验收。

## 新包与截图

本轮新包：

`/Users/Henry/code/Codync/.nsh/out-native-chat/Codync NSH.app`

它是 arm64 开发预览、ad hoc 签名；不是旧 `nsh-client/.nsh/out-preview/` 产物，不是正式公证安装包。

已查看本轮原生渲染截图，核对侧栏、顶栏、消息/代码、图片预览、Composer、Bot 创建/群聊成员和设置字段：

- `/Users/Henry/code/Codync/.nsh/visual/native-chat-connected.png`
- `/Users/Henry/code/Codync/.nsh/visual/native-bot-create.png`
- `/Users/Henry/code/Codync/.nsh/visual/native-group-edit.png`
- `/Users/Henry/code/Codync/.nsh/visual/native-bot-settings.png`
- 主路由原生测试采集：`/Users/Henry/code/Codync/.nsh/visual/nsh-01-bots.png` 至 `nsh-11-usage.png`。

**截图限制：**NSH 日志报告 WindowServer 图像为空，自动使用进程内原生渲染。另对隔离启动的新包调用系统窗口抓图，ScreenCaptureKit/screencapture 返回 `px_capture_unavailable`，没有生成可用系统抓图。上述文件是本次 macOS 原生渲染的真实测试产物，但不等同于系统屏幕抓图。没有取得官方同状态配对截图，不给出 90% 或 100% 相似度/完成度。

## 仍未验收或未齐的关键项

- 有可用模型凭据/Agent 时，成功回复和连续流式内容、边输出边编辑草稿、审批、忙碌排队/停止完整闭环；本次仅验证真实失败恢复及既有 SSE 单测/Host 协议烟测。
- 模型/Thinking 菜单接线和目录 UI 已实现；未用真实模型目录/凭据完成切换后推理验收。
- 附件 Host upload/readUpload、图片 UI 预览已实际通过；系统文件 picker 选入、待发附件移除、代码复制的系统剪贴板结果未做自动实机验证。
- 群聊创建/成员配置/编辑/删除通过；多 Agent 真正依次回复、@成员路由未做有凭据验收。
- Bot 行右键/拖拽排序/分组折叠、文件模板导入导出、全部官方编辑字段、多电脑 roster 尚未齐。现有群聊成员仍是可选择列表，未迁移为系统表格/列表控件。
- 正式 Developer ID 签名、公证、安装升级，以及真实账户、手机和远程通道未验收。Workflows/SSH 等外围模块本轮没有扩展。

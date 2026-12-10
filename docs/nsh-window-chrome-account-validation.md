# 窗口 chrome 与账户确认边界增量验收

基线：`nsh-rewrite` / `e8d854a557babc74d00760ddf9f336c1b9678c96`。本批先按用户最新 UI 反馈调整窗口结构，再继续安全范围内的账户确认代码。没有操作真实 Clerk、持久 Keychain、生产账号、手机或 Cloud/Relay；确定 ACP/Host fixture 也不被称作真实模型。

## 用户指定 UI 修改

> “上面的bar删了， 红绿灯下移， 前进后退按钮删了”。配图位于用户消息附件 `pasted-1796455842.png`。

只读结构依据：官方 `official-electron/apps/desktop/src/renderer/views/WindowBar.tsx`、`ChatWindow.tsx`、`NavRail.tsx`；NSH 0.8.0 公共 API `nsh-core::desktop::{TitleBarStyle::Hidden, TitleBarOptions::controls_offset}`、`nsh_base::title_bar()`，以及 macOS adapter 对 AppKit `standardWindowButton` 的位置处理。未修改 `official-electron/`、`nshm/` 或全局设置。

- 删除原来常驻的 46px 可见工具栏及其 Codync 标题、Back/Forward、全局搜索、侧栏切换；清除只供 Back/Forward 使用的访问历史状态与控制代码。Back/Forward 是按用户要求移除，不宣称仍能回退/前进。
- macOS 主窗改用 NSH 原生 hidden titlebar；保留系统原生交通灯，不手绘控件。通过 `TitleBarOptions.controls_offset = (12, 28)` 下移 AppKit 控件；标题栏高度配置为 46pt，由平台按系统按钮实际位置计算其占用区域。
- 全局搜索和侧栏折叠迁到 NavRail 顶部；账户仍在 NavRail 底部。Bot 详情、编辑/模板/导出、线程、Trace、更早历史功能迁入 Bot 侧栏标题区同一个真实「聊天操作」菜单，详情面板原行为不变。
- 对话当前 Bot 身份保留为聊天区域的 accessibility label（非可见上栏），Bot roster 仍保持官方行选择标签与真实点击行为。

## 验收与截图边界

macOS `App.test.tsx` headless/native 均 **6/6**；断言可见 WindowBar、Back 与 Forward 均不存在，NavRail 搜索和侧栏功能仍可用，详情菜单可打开。真实隔离 Host `HostFlow.test.tsx` 通过 headless/native，覆盖 Bot/群聊建立、编辑、删除、模板、菜单/对话目标和草稿流程；它使用 `/usr/bin/false` 作为不提供模型回复的管理测试 Agent，不是聊天成功或模型验证。Host 2.57.2 在临时 HOME 与 `CODYNC_HOME` 中运行，完成后 Host/Bot 已停止/清理。

正常视觉证据来自 `tools/visual-chat-qa.py` 的真实隔离 Host 2.57.2 + 确定 ACP；中英多轮、Markdown、代码块、640×400 插画均为 fixture，`realModel:false`。通过 `NormalScene.test.tsx --target macos`，截图已打开检查：

- `.nsh/visual/normal-scene-image.png`
- `.nsh/visual/normal-scene-typography.png`
- `.nsh/visual/normal-scene-multiline.png`

新图中原工具栏内容已消失；搜索、侧栏图标位于 NavRail 顶部，Bot 名称/头像不再占上方标题区，聊天列与 Composer 正常。它是 SDK **进程内绘制**；测试日志明确提示 WindowServer 截图为空。该图未呈现实际 AppKit 交通灯，故只能审查应用布局，不能声称红绿灯下移已由物理屏幕实拍验收；实际位置依赖 NSH/macOS 原生 API。没有同状态官方截图配对，不报告相似度。

## 账户确认与回调边界（仅代码/隔离单测）

- 新增 `account_controls.rs`，将登录、设备登记、退出统一为确认票据；每个票据单次使用、绑定 Journey epoch、当前用户/登录阶段，并拒绝同一确认期间的重复请求。
- Journey 观察账号配置、恢复、登录开始/完成/取消、退出等边界；同用户的会话/配置边界也会使已打开确认与晚到登记回执失效。待处理的任何账户操作阻止新确认。
- 系统 callback 的提交门控把 `BeginSignIn` 纳入重复/冲突操作过滤；只允许精确 scheme/host/path + query，拒绝路径后缀、相似 host、fragment、控制字符及过期阶段。秘密仍走 `Secret`，不写日志。
- 新增同用户边界、旧登记票据、确认取消/重放、跨用户、晚边界回执、pending 操作及精确 callback 单测。本批仅测试合成的内存快照，没有发起真实 OAuth，也没有触碰 Keychain。

真实 Clerk 测试租户/callback allowlist、浏览器登录、Keychain 写入/恢复、Cloud 设备登记、手机扫码/核码/审批、Relay/iPhone 双向消息均未验收。需要用户在后续明确给出隔离测试租户/网络范围与 Keychain/设备授权后，由用户本人在系统浏览器/手机完成凭据输入与核验；秘密不得进入聊天、日志或仓库。

## 可复现检查

最终机器报告：`.nsh/validation-window-chrome-account/delivery-report.json`；命令日志：同目录 `rust-checks.log`、`native-checks.log`、`package-smoke.json`。运行遵循 `tools/isolated-nsh.py`：临时 HOME/CODYNC_HOME、关闭账户 bootstrap、保留构建用 RUSTUP_HOME/CARGO_HOME。

| 检查 | 状态 |
|---|---|
| `cargo fmt --all -- --check` | 通过 |
| `cargo check --workspace` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo test --workspace` | 通过；22 + 8 + 51 passed，3 ignored |
| `nsh check nsh-client` | 通过 |
| `App.test.tsx` headless/native | 均 6/6 通过 |
| `HostFlow.test.tsx` 隔离 Host headless/native | 均通过；Agent 明确不是模型 |
| `NormalScene.test.tsx --target macos` | 1/1 通过；正常视觉 fixture，非模型 |
| `codesign --verify --deep --strict` / arm64 / 隔离启动 | 以机器报告的最终包哈希为准 |

新包 ad-hoc 开发签名，未公证。物理 AppKit 交通灯位置与真实账户/手机流程仍明确未验收。

## 文件与证据

- `nsh-client/src/lib.rs`
- `nsh-client/src/account_journey.rs`
- `nsh-client/src/account_controls.rs`
- `nsh-client/App.test.tsx`
- `nsh-client/NormalScene.test.tsx`
- `nsh-client/HostFlow.test.tsx`
- `docs/nsh-element-matrix.md`
- `docs/nsh-ui-parity.md`

截图为进程内 fixture；无真实模型、无真实账号/设备、无 WindowServer 实拍。修正 UI 后仍需用户查看实际 app 上的系统交通灯位置，必要时再调整 native offset。

## 2026-12-05 最终收尾

接续当前工作树而非历史提交，未覆盖原有未提交改动。最新增量新增群聊提及候选键盘焦点/方向键/Escape，以及相应测试；键盘增量没有 Host 端验收，且该 Host 键盘/群路由专项已达到既定熔断次数，本轮未重跑，故不能把它报告为通过。原有点击候选与确定 ACP 路由证据仍按前批范围计算。

本轮可复核结果与证据（均使用 `tools/isolated-nsh.py` 的临时 HOME；不触碰生产 Host/账号）：

| 检查 | 结果 | 日志/产物 |
|---|---|---|
| `cargo fmt --all -- --check`、`cargo check --workspace` | 通过 | [.nsh/validation-closeout-rust.log](/Users/Henry/code/Codync/.nsh/validation-closeout-rust.log) |
| `cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` | 通过；81 passed、3 ignored | [.nsh/validation-closeout-rust-tests.log](/Users/Henry/code/Codync/.nsh/validation-closeout-rust-tests.log) |
| `nsh check`、`App.test.tsx` headless/native | 通过；6/6、6/6 | [nsh check](/Users/Henry/code/Codync/.nsh/validation-closeout-nsh-check.log)、[App headless](/Users/Henry/code/Codync/.nsh/validation-closeout-app-headless.log)、[App native](/Users/Henry/code/Codync/.nsh/validation-closeout-app-native.log) |
| `UiVisual.test.tsx --target macos` | 通过；11 路由 | [UI visual log](/Users/Henry/code/Codync/.nsh/validation-closeout-visual.log) |
| 双语聊天正常场景 native fixture | 通过；1/1，确定 ACP、非模型 | [NormalScene log](/Users/Henry/code/Codync/.nsh/validation-closeout-normal-scene.log) |
| arm64 `.app` 打包、`codesign --verify --deep --strict`、隔离离线启动 | 通过；20 秒后仅清理本任务进程组 | [package log](/Users/Henry/code/Codync/.nsh/validation-closeout-package.log)、[launch report](/Users/Henry/code/Codync/.nsh/validation-closeout-launch.json) |

最终开发包：[Codync NSH.app](</Users/Henry/code/Codync/nsh-client/.nsh/out-closeout-20261205/Codync NSH.app>)，可传发压缩包：[Codync NSH macOS arm64.zip](</Users/Henry/code/Codync/nsh-client/.nsh/out-closeout-20261205/Codync NSH macOS arm64.zip>)。执行文件 SHA-256：`3e1091f4340182a89421815c2951bdd105a772883a8f6f7a6eea649a3b055073`。包为 ad-hoc 开发签名，未作 Developer ID 签名/公证/安装升级验收。

最新聊天截图 [normal-scene-image.png](/Users/Henry/code/Codync/.nsh/visual/normal-scene-image.png) 为隔离 Host/非模型 fixture 的 NSH 进程内渲染，视觉已复核消息层级、Composer 和 640×400 图片比例；仍不是 WindowServer 实拍，不能据此验收实际交通灯位置。真实 Clerk/Keychain、手机配对、系统 picker/general pasteboard、审批与 Relay/iPhone 互通未验收。

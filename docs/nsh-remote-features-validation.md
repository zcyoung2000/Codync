# 远程附件、审批与运行控制增量验收

> 2026-12-07：以下 Rust UI 验收保留为历史；旧包和专属驱动已移除，不代表新 TSX 通过。当前状态及停止条件见 [状态矩阵](nsh-tsx-status.md)，恢复依据见 [清理记录](nsh-tsx-cleanup-20261207.md)。

后续回复/反应、Agent readFile、队列专用操作与当前包见 [新批次验收](nsh-remote-conversation-validation.md)。本页的 ff6f480 成果与未迁移清单保留为当时范围，不能把历史状态误作当前实现。

基线 `2f6b2a1274a37c00630e1399c1fc6100d73ed694`，原目录与 `nsh-rewrite` 分支继续。NSH 仍锁定 0.8.0；没有升级 SDK、改全局配置、操作生产 Host/账户、恢复或另开旧任务。此页是新批次证据，不能与前批真实 Pi 运行、私有 Relay 或配对 native 用例重复计数。

## 已实现的实际操作

- 当前电脑的加密 `ChannelCall` 接通 `upload`、`readUpload`、`respondPermission`、`agentModels`、`updateBot`。普通发送带 `clientNonce` 和实际上传 ID，支持附件单独发送；不回退本机 HTTP。
- 上传遵循官方 UUID、文件名、offset、done 与最终 attachment 回执；每块 384 KiB。客户端单文件 20 MiB，每 Bot 最多 8 个待发送文件，待发送内容预算 40 MiB（包括移除后仍在途的文件）。Host 2.56 源码上限为 100 MiB，客户端的较小上限会明确反馈。
- 收到的聊天上传文件按需通过加密通道分块读取，核对 offset、稳定的总大小、分块边界及 EOF；下载最多 8 项，预算另为 40 MiB。PNG/JPEG/GIF/WebP 栅格图片校验尺寸后用内存 data URI 预览；UTF-8 文本最多预览 4,000 字符。其余格式只显示已接收状态。完整字节仅在用户另存为时写所选路径；该系统保存面板尚未验收。
- 移除 Composer 文件会停止后续分块并从下一条消息排除，不声称删除 Host 上已接收的分块。官方没有此处可用的删除上传 RPC，失败/移除可能留下服务器孤立上传，本批未实现其回收。
- 审批从真实 permission entry 的 options 取得 optionId，支持允许/拒绝。按电脑、Bot、entry、连接世代及 pending 状态校验，提交后禁用重复操作，收到已结束卡片后折叠。不会把任意字符串映射为允许，也不会执行卡片显示的命令。
- 原生菜单显示 Host 报告的 Agent 安装/登录状态、模型候选和对应模型选项；可刷新能力。高级表单提交用户填写的模型 ID / modelOptions JSON；JSON 解析错误有反馈，表单绑定打开时的 Bot/epoch，切 Bot、换连接或退出不会把旧设置应用到新目标。仅 Host 回执表示保存成功，实际生效需 Agent 回报。本 fixture 没有填充模型候选，验证使用高级 ID/JSON。
- pending key 阻止双击重复发送、停止、历史、审批、设置或分块。断线/重同步中止分块，重连不自动重放；未知上传需用户明确重新上传，并生成新 UUID。晚到设置回执不能复活已删除 Bot。历史使用所有 entry 的最小 seq 翻页，包括不显示的工具项，并记录已读完状态。消息尾随与 Composer 保持在同一原生滚动区。

## 2.56 参考与 2.57.2 实测的边界

只读依据：

| 行为 | 官方源码 |
| --- | --- |
| 分块上传、读取、send 附件、updateBot、respondPermission | `official-electron/host/src/api/bots.rs` |
| UUID、文件名、100 MiB Host 上限、分块顺序 | `official-electron/host/src/chat/uploads.rs` |
| 384 KiB 分块与读取循环 | `official-electron/apps/desktop/src/renderer/client/host-client.ts` |
| pending / options / optionId 与结束卡折叠 | `official-electron/apps/desktop/src/renderer/views/chat/PermissionCard.tsx` |
| hello 与 agentModels | `official-electron/host/src/api/host.rs` |
| 模型/选项菜单和高级设置 | `nsh-client/src/chat_ui.rs` 的既有本地实现及官方 `Composer` / `bot-store.ts` |

`official-electron/host/Cargo.toml` 是 **2.56.0**；独立运行的已安装 Host hello 实际为 **2.57.2**。新 `host-capabilities.json` 保存其公开字段名和布尔能力，确认 analytics=false。2.57.2 还声明 `chatModel`、`autoResend`、`botThreadStatus`、`renameThreads`、`threadFollow` 等标志；不据此猜测额外 RPC 或线程参数。普通 Bot 仍使用参考源码明确的 updateBot，并经确定 ACP 验证实际模型/Thinking 生效。

扩展功能仅对已核对的确切版本 2.56.0 / 2.57.2 开启；其他版本明确禁用扩展，文字基线保留。群聊/线程的单一 Agent/模型菜单禁用；线程需要独立协议迁移。未把 installed=true 当登录成功，未启动任何用户已安装的真实 Agent。

## 账号、回调与会话审查

- 登录开始前增加确认：系统浏览器登录过程中会向 NSH 独立 Keychain 服务保存客户端/会话凭据。设备登记另有明确确认，确认后还要核对当前用户与 pending 操作。
- URL 只接受准确的 `dev.codync.desktop.nsh://callback` origin 和 query；拒绝 fragment、控制字符、相似域名/路径。只在有效等待阶段且没有完成/取消/退出/换配置操作时提交回调，避免系统重复投递重复入队。URL/ticket 继续使用 Secret，不写日志。
- 账户页单列回调声明、Keychain 服务 `dev.codync.desktop.nsh.accounts.v1`、本次登录的设备登记回执；不从 SignedIn、电脑列表或本机配对设备推断“此安装已登记”。晚到登记回执不跨用户/退出保留。
- 账户边界成功回执清空远程消息、附件和草稿；编辑器也随 epoch 清空。既有恢复流程只恢复此前授权保存的会话；此次没有实际调用真实 Clerk、Keychain 或生产 Cloud 登记。

安全可执行入口及最少人工步骤：

1. 仓库已带 Clerk publishable key / cloudURL 公开字段，并非缺少配置文件；尚未验证它们是否对应可用测试租户及 callback allowlist。先核对 `nsh-client/account-config.json`，或用既有 `CODYNC_CLERK_PUBLISHABLE_KEY` / `CODYNC_CLOUD_URL` 覆盖为明确授权的测试配置。不能把私钥/密码写配置、仓库或聊天。当前没有已授权的测试登录/设备资料；隔离截图关闭自动账户恢复，不能据其“未初始化”推断公开配置不存在。
2. 正常新包中「电脑与连接 → 账户 → Apple/Google/GitHub → 继续登录」，用户在系统浏览器自行输入凭据并完成验证，核对回到同一安装。确认 Keychain 仅命中上述独立服务；本批只审查代码和声明，尚未实际投递 callback 或验证存储。
3. 「注册此 NSH 设备 → 登记此安装」，核对本次登记回执；再在 Cloud / Relay 选择明确授权的测试电脑，必要时单独批准测试 Host 入账。这里不批准手机。
4. 一台真实 iPhone 对独立测试 Host 扫码、核对双方设备/六位码并批准，验证双向文本/文件、跨网 Relay、断线和撤销。需要用户明确授权测试账户、Keychain 读写、测试 Host 的网络范围与设备操作；不修改生产绑定或重启实例。

## 本批真实测试与 fixture 边界

`remote-features-qa --native` 使用独立 HOME / CODYNC_HOME、loopback Host、正确关闭 analytics 的临时数据库、RAM 生成协议 peer 和确定 ACP。peer 由该 fixture 的本地 API 批准；它的平台是 macos，**不是 iPhone**。

macOS native 测试运行与正式界面相同的 `remote_chat_ui::surface` 和状态机。debug-only adapter 通过临时目录的 0600 Unix socket 把请求交给真实加密 Channel；它不创建 SignedIn 状态、不读取 Keychain，也不返回假的 Host 成功。正常账号路径仍使用 RemoteRuntime；真实 Clerk 登录后的该路径 E2E 尚未验证。测试附件按钮仅装入本 fixture 创建的 PNG/900,000-byte 文件，不操作或验证系统 picker/general clipboard。

本次 native 用例实际点击并验证：

- 两个附件共 4 次上传分块；发送后 4 次加密读取；客户端镜像与两份原始 fixture 逐字节相等，图片实际内联渲染。
- 高级模型 qa-large + `{"thinking":"high"}` 保存；确定 ACP 后续实际回报 `NSH_MODEL_OK model=qa-large thinking=high`。
- 两张真实 Host permission 卡的允许与拒绝，Host selected 分别为 yes/no，确定 ACP 返回对应结果，未执行真实命令。
- 主动断线后禁用、重连与保留未发草稿，Host 历史无该草稿，未自动发送。
- **故障注入**：下一上传由真实 Host 写入成功后，测试 bridge 丢弃回执并断开。这是确定的回执丢失 fixture，不声称真实公网丢包。UI 两文件转为未确认；重连后仍需明确重新上传。旧 UUID 的成功 Host 写入计数保持 1；手动重新上传使用新 UUID。整条用例共 9 次实际成功 upload 写入。
- 从真实 Host 撤销 peer 后现有加密会话失效，新握手被拒绝，发送/附件/停止禁用。仅删除自建 Bot，停止自建 Host/测试进程。

记录根目录 `.nsh/validation-remote-features/`。`native-protocol-report.json` 与 `native-source-hashes.json` 是当前一次成功结果；`checks.json` 记录实际命令/退出码/源码哈希。准备阶段失败保留在 startup / screenshot-path / json-input 命名日志中（Unix accept 继承 nonblocking、截图相对路径、测试输入需先 clear），已修正并通过，未用失败结果冒充通过。`acp-wire.jsonl` 是追加诊断，不能用其累计条数当本次统计。

## 复现

必须从仓库目录运行，cargo 构建结束后再启动控制器，避免 native 内部构建争用 cargo 锁：

```sh
mkdir -p .nsh/validation-remote-features
python3 tools/isolated-nsh.py cargo build -p nsh-app-codync-nsh --example remote-features-qa --message-format=json > .nsh/validation-remote-features/build.jsonl
python3 - <<'PY'
import json, subprocess
from pathlib import Path
rows = [json.loads(s) for s in Path('.nsh/validation-remote-features/build.jsonl').read_text().splitlines() if s.startswith('{')]
exe = next(r['executable'] for r in rows if r.get('executable') and r.get('target', {}).get('name') == 'remote-features-qa')
subprocess.run(['python3', 'tools/isolated-nsh.py', exe, '--native'], check=True)
PY
```

## 检查、截图与剩余缺口

本批 fmt check、workspace check、clippy all-targets -D warnings、workspace tests、nsh check、App headless/native、UiVisual native、RemoteAccess headless/native 与新 RemoteFeatures native 均通过。workspace **64 passed / 3 ignored**，新增 15 条状态/边界单测；此次不重跑未改动传输的旧配对/Direct/私有 Relay 用例，也不把前批通过计入本批。产物签名/哈希/隔离启动结果以新 `delivery-report.json` 为准。

新包 `.nsh/out-remote-features/Codync NSH.app` 已重建，Mach-O SHA256 `65693b6b5f4056f994271935b0bdc86b1fe243540127975b8a8736e68b1c5a74`，codesign deep/strict 验证通过，为 ad-hoc 开发签名，未做 Developer ID/公证。新包在隔离 HOME/CODYNC_HOME、关闭自动账户恢复的环境存活 20 秒后正常停止。Info.plist 已核对 callback scheme；没有注册或测试系统 URL 投递。最终打包命令退出 0，耗时 192.7 秒。早一版等待脚本曾在 150 秒到期，原 SDK 子进程继续成功完成；随后修复无 Bot 时高级面板误显示，补充离线可见性断言、重跑必要检查并重新构建最终包，早版已归档且不作交付。SDK 仍报 1 条打包 warning，摘要未展开；日志和报告如实保留。包内未检出 debug 工作台 banner 字节，不把它作为正式产品入口。

新截图 `.nsh/visual/remote-features-connected.png`、`remote-features-revoked.png` 已查看，图片、操作状态和布局可见；属于 SDK **native 进程内 render**，WindowServer 仍为空，不是物理窗口实拍，不打相似度分数。顶部“隔离工作台”测试按钮不属于正常产品界面。

未验收/未迁移：真实 Clerk/Keychain/生产设备登记/真实 iPhone/生产 Cloud Relay/正常登录后 RemoteRuntime UI 全链路、跨真实 Agent 切换、模型候选目录实际填充、Agent 主动共享文件 readFile/工件、远程回复/反应/decision/队列专用操作、系统选文件/另存为/通用剪贴板、真实模型审批/多 Agent。上述状态不因确定 ACP 或协议 peer 而升级。系统工作台审批未重试、未换通道；本次只运行批准范围内的独立协议/native fixture 和普通离线包 smoke。

# 远程回复、反应、Agent 文件与队列增量验收

> 2026-12-07：以下是旧 Rust UI 历史接线/用例，其专属文件已清理；新 TSX 覆盖以 [状态矩阵](nsh-tsx-status.md) 为准，原熔断保留。恢复来源见 [清理记录](nsh-tsx-cleanup-20261207.md)。

基线 `ff6f4807341632f9496b21167e79c4ac8e6fe102`，继续原目录和 `nsh-rewrite`。前批附件、审批、模型与账号入口见 [前批记录](nsh-remote-features-validation.md)。本批不修改 `official-electron/`、`nshm/`、其他 worktree 或全局设置，不操作真实账户、Keychain、手机或生产实例。NSH 仍为 0.8.0；仅新增 `sha2 0.10.9` 依赖。

## 本批可用操作与真实状态

| 操作 | 客户端行为 | Host 确认与限制 |
| --- | --- | --- |
| 回复与引用选段 | 消息原生菜单「回复」，Composer 显示目标预览；可在原生输入框手动填写选段、取消引用 | 仅发送 `replyTo` ID 和可选 `replyPart`，不伪造最终 quote/author；同一 Bot 的 user 或 final agent 消息，选段最多 4000 UTF-8 bytes。消息中的引用采用 Host `data.replyTo` |
| 反应 | 原生菜单提供六种快捷反应；自己的 chip 可移除，Agent 反应按 author 只读展示 | `react {entryId,emoji}` 返回 canonical entry，按 rev 合并；不乐观切换。同一 entry 共用 pending key；未知结果不自动重试，否则 toggle 会被撤销 |
| Agent 共享文件 | 从 final agent `data.files` 展示文件卡，通过 `readFile {entryId,fileId,offset}` 按需读取 | 绑定电脑/Bot/entry/file；UUID、文件名、size、SHA-256 元数据严格校验。完整分块、稳定总大小与 SHA-256 相符后才允许预览或保存；共享缓存与用户上传 ID 分离 |
| 图片与二进制文件 | 受限栅格图内存预览；UTF-8 文本预览沿用现有限制；其他格式显示已接收 | 单文件 20 MiB，incoming 与原有 readUpload 合用 40 MiB/8 项预算；按元数据预留大小。损坏/变更的元数据、块长或摘要不会显示旧缓存；完整字节另存为仍需用户选择路径 |
| 排队消息撤回 | 当前 Bot 的真实 `status:queued` user entry 显示在独立 tray，不混入普通 transcript | `unqueue {botId,entryId}` 的 `{}` 回执不等于删除成功；等待 Host SSE `removed:true,status:cancelled` 后消失。同一队列项与立即处理共用 pending key |
| 排队消息立即处理 | tray 的「立即处理」发送 `steer {botId,entryId}` | 等待真实 Host 状态，回执后禁重复。普通 ACP 不支持 live steering 时由 Host 中断当前 turn 再处理队列；不宣传为模型原生无中断 steering |

所有菜单、分块和回执经过现有电脑/epoch/Bot/entry 授权门控；删除、重同步、退出和断线不会重放变更。重连保留未发送文字，但重新选择引用；反应故障后的重连读取 canonical 状态，不补发 toggle。群/线程队列专用动作保守禁用，未猜造线程参数。引用跳转、自动抓取系统文本选区、完整 emoji picker 和工件管理尚未实现。

原生引用输入框保持挂载，避免每个字符重建而丢焦点、截断选段。每次选择引用产生仅客户端使用的 generation，区分同一消息的重复选择；重选清空旧选段，旧发送回执不能清掉新引用，该标识不发送给 Host。native 测试重选同一目标、核对清空和完整输入，Host quote 与 ACP 收到的引用说明再独立校验。发送按钮通用禁用提示补充空稿条件。

## 协议依据与能力边界

只读官方源码是 2.56.0；本批实际启动的安装版 Host hello 是 **2.57.2**。代码仅对 2.56.0 / 2.57.2 的已核对契约开放扩展，未知版本禁用扩展并保留文字基线；2.56.0 是源码契约依据，本批未另跑该版本二进制。

- `official-electron/host/src/api/bots.rs`：send replyTo/replyPart、react、steer/unqueue。
- `host/src/chat/replies.rs`：引用归属、whole quote/选段限制及给 Agent 的说明。
- `host/src/api/files.rs`、`host/src/chat/files.rs`：final agent、真实 author、immutable 文件快照、384 KiB 块与摘要。
- `apps/desktop/src/shared/files.ts`：完整大小、严格块长和 SHA 校验。
- 官方 `ChatRows.tsx`、`QueuedMessages.tsx` 与队列 store：真实 queued entry、引用和反应投影。
- `host/src/store/entries.rs`：history 使用 NOT_REMOVED 过滤。撤回的验收因此保存真实加密 SSE tombstone，不能从默认 history 中找不到已移除条目反推撤回失败或成功。

没有把 hello 的线程/模型 flags 当回复或文件 RPC 的授权。实际 2.57.2 MCP `tools/list` 确认 `send_file` 及参数字段；运行时拒绝非语音文件携带 `text` caption，fixture 已按实际契约改为只传 path/name。`shared-probe.json` 与已脱敏的 `shared-probe-acp-wire.jsonl` 保存该独立隔离探测，最终成功并通过加密 readFile 读取两个真实文件；完整字节校验另由 native 用例证明。

## 可重复的真实 Host / 加密 / native 整合

`examples/remote-features-qa.rs --native --conversation` 复用生产 `remote_chat_ui::surface`、`RemoteChat` 和同一 action 门控。独立临时 HOME/CODYNC_HOME、loopback Host、关闭账户 bootstrap/analytics、临时 macos peer、确定 ACP。debug-only 0600 Unix socket 只是把 native 动作交给真实加密 Direct Channel；没有构造 SignedIn、伪造 Host 成功、读写真实 Keychain 或回退本机聊天 HTTP。该测试不是正常登录后 RemoteRuntime UI 的全链路，也不是 iPhone。

新用例验证：

1. 原生菜单添加/移除 👍，真实 Host canonical on/off；Host 生成选段引用，ACP 收到正确引用说明。
2. Agent 通过实际 MCP `send_file` 发布 PNG 和 900000-byte bin，Host 创建真实文件 entry；native 发出四次 readFile，镜像内两份完整字节与 fixture 原件逐字节一致，另有 SHA-256 验证和图片内联渲染。
3. 长 turn 中发送两条队列消息，一条撤回，真实 SSE 变 cancelled/removed，且 ACP 从未收到它；另一条立即处理并收到确定 ACP 回复。实际 steer/unqueue 各一次。
4. Host 已成功写入下一反应后，bridge 故障注入丢弃回执并断开。重连后 👍 保留，整个场景 react 总次数为三次（初始 on/off 加这一次），没有自动 toggle 重放。此为确定故障注入，不冒充公网丢包。
5. 未发草稿不重发；撤销真实 Host peer 后已有通道关闭、新握手被拒，发送/附件禁用；删除自建 Bot，停止自建 Host。

新增十条 Rust 单测覆盖引用归属/晚回执、新旧 rev、队列相反动作去重、非法文件元数据、严格分块/摘要/空文件、author 变化中止续传、未知版本/断线以及 40 MiB 元数据预算与缓存命名空间。预算测试在尚未接收任何字节时接受两份 20 MiB、拒绝第三份 1 byte。

新场景的 `native-protocol-report.json` 中旧附件/模型/审批字段为 false/0 表示此场景未执行，不等于这些功能回归失败；同一源码另用 `--native --conversation --regression` 运行旧 RemoteFeatures，证据单列在 `regression/`。该回归重新验证上传/读取、模型 Thinking、允许/拒绝、上传回执丢失、重连与撤销，不复用上批结果冒充本批通过。

全部结果位于 `.nsh/validation-remote-conversation/`：`checks.json`、`native-checks.json`、两个场景各自的 report/log/source hashes、最终 `delivery-report.json`。fmt/check/严格 clippy/workspace tests/nsh check、App headless/native、UiVisual native、RemoteAccess headless/native 均执行。Rust 合计 **74 passed、0 failed、3 ignored**；ignored 没有算通过，本批未无故重跑旧 private Relay/配对测试或真实模型。

准备过程的菜单关闭时序、fixture cwd/staging、非语音 caption、原生引用输入焦点与 history 移除过滤失败均按命名前缀保留原始日志/报告；最终成功结果与失败档案分开。MCP 错误诊断屏蔽凭据环境值、opaque 参数与 URL，仅保留限定长度的原因；不保存原始凭据或完整 MCP 配置。

### 复现命令

必须先完成 cargo 构建再启动控制器，避免内部 native 构建争用 cargo target；不硬编码缓存 executable：

```sh
mkdir -p .nsh/validation-remote-conversation
python3 tools/isolated-nsh.py cargo build -p nsh-app-codync-nsh --example remote-features-qa --message-format=json > .nsh/validation-remote-conversation/build.jsonl
python3 - <<'PY'
import json, subprocess
from pathlib import Path
rows = [json.loads(s) for s in Path('.nsh/validation-remote-conversation/build.jsonl').read_text().splitlines() if s.startswith('{')]
exe = next(r['executable'] for r in rows if r.get('executable') and r.get('target', {}).get('name') == 'remote-features-qa')
subprocess.run(['python3', 'tools/isolated-nsh.py', exe, '--native', '--conversation'], check=True)
subprocess.run(['python3', 'tools/isolated-nsh.py', exe, '--native', '--conversation', '--regression'], check=True)
PY
```

`RemoteConversation.test.tsx` 只能由控制器带起；不得脱离临时隔离环境改为连接生产 Bot。系统 picker/general clipboard 的旧审批阻断保持，不重试卡片或更换启动渠道。

## 截图与 UI 边界

已审查 `.nsh/visual/remote-conversation-{quote,files,queue,revoked}.png`。它们是 SDK **native 进程内绘制**，WindowServer 画面为空；不是物理屏幕实拍、真实模型或手机证据。顶部明确标出的隔离控制器按钮只存在 debug fixture，正式包不应包含该工作台 banner。

引用、文件摘要/图片、队列与撤销状态均可见。测试用梯度 PNG 有完整文件内容和字节校验，不把巨大单色图当界面成果。远程 surface 仍有较宽留白、简化 roster/气泡与快捷反应菜单；没有同状态官方成对截图，不给相似度或全 UI 完成结论。系统另存为/选文件、原生选区与 general clipboard 仍未验收。

新包路径 `.nsh/out-remote-conversation/Codync NSH.app`；构建退出码、严格 codesign、Mach-O/bundle 哈希、callback 声明和隔离 20 秒启动以同目录 `package.json`、`package-smoke.json`、`delivery-report.json` 为准。ad-hoc 开发签名不等于 Developer ID/公证；包启动不等于真实账号或物理窗口验收。审查中曾完成一版包，随后发现同目标重复引用的本地世代问题；其校验元数据已归档在 `before-quote-generation/`，不作为交付。最终包在补齐重选/晚回执防护、完整检查和两项 native 测试后重新构建，以最终机器报告的源码/二进制哈希为准。

最终 Mach-O SHA-256：`14c6209688d0bdb2469eeff016b1183426eab2fbe33323da24bc755961b83d9b`。arm64，codesign deep/strict 通过；打包及校验共 241.2 秒，SDK 摘要仍有 1 条未展开 warning（严格 clippy 无 warning）。隔离 HOME/CODYNC_HOME、关闭账户 bootstrap 后存活 20 秒，随后停止自建进程组；wrapper HOME 按证据策略保留。没有重试系统工作台审批、启动 picker/剪贴板工作台或进行真实账户/设备操作。

## 账号到手机：代码入口、证据与必须人工完成的环节

本批只审查既有账号链路，未进行新的真实登录或设备登记。已有公开配置文件 `nsh-client/account-config.json`，不能误报缺少配置文件；公开值存在也不能当测试租户或账户授权。

| 环节 | 已有代码/入口与本批证据 | 仍缺什么 |
| --- | --- | --- |
| Clerk 开始登录 | 「电脑与连接 → 账户 → Apple/Google/GitHub → 继续登录」；先确认浏览器和 NSH 独立 Keychain 写入影响；源码审查 | 明确授权的测试账户/租户，用户自行完成浏览器验证 |
| 系统 callback | `next_url_scheme_open_for` 监听，准确 origin/阶段/attempt 校验；不把回调 URL 写日志；bundle 声明 `dev.codync.desktop.nsh://callback` | Clerk allowlist、系统实际投递、真实身份建立未验收 |
| Keychain 会话 | 独立服务 `dev.codync.desktop.nsh.accounts.v1`，运行时 worker 承担 I/O；本批 workspace 单测回归 | 真实持久化、重启恢复、退出清理需要明确授权；本批无真实读写 |
| 安装登记 | 「注册此 NSH 设备 → 登记此安装」单独确认；Journey 仅接受同登录 actor 的登记回执 | 用户选定测试账户并确认设备公钥/名称；不是 Host 入账或手机批准 |
| 配对与加密 | 临时 macos peer 在独立 Host 批准，Direct 上完成上述真实 native RPC/events/撤销 | 手机扫码/双方六位码/设备名核对；本批未重跑旧配对 UI 用例 |
| Cloud / Relay | 「Cloud / Relay → 授权电脑 → 连接 → 打开远程对话」；既有公钥 pinning/连接路径保持 | 正常登录后列表/Direct/生产 Relay、本批新 RPC 经 Relay 及真实跨网未验收；旧私有 Relay 是历史证据 |
| iPhone 双向消息 | 没有以 fixture 或 macos peer 代替手机 | 一台真实 iPhone；用户在独立测试 Host 批准后，验证双向文本/文件/回复/反应、重连、撤销 |

最少人工操作顺序：先明确授权测试租户/账户、隔离 Host、Keychain 与网络范围；在新包账户入口完成系统浏览器登录和 callback；单独登记安装、核对登记回执/目标电脑公钥；手机扫描独立 Host、双方核对设备与六位码再批准；分别检验 Direct 与跨网 Relay，最后撤销测试 peer 并确认旧/新通道失效。秘密只在浏览器/系统会话通道输入，不发送到聊天、日志或仓库。现有授权不包含这些真实账户/设备变更，因此本批止于安全的代码审查与隔离协议证据。

其他未完成：真实模型审批触发、真实多 Agent、实际 Agent 切换/完整模型候选目录、decision/工件、群/线程共享文件与队列专用语义、手机 UI 与生产账号链路。不把确定 ACP、正常离线包或全绿测试提升为上述验收。

# NSH 远程账号与消息链路：2f6b2a1 批次验收

> 2026-12-07：此页是已移除 Rust UI 的历史验收，不能证明新 TSX Remote 可用，也不能照旧命令重启熔断测试。当前入口禁用状态见 [TSX 状态矩阵](nsh-tsx-status.md)；旧源码来源见 [清理记录](nsh-tsx-cleanup-20261207.md)。

后续附件、审批、运行设置见 [ff6f480 批次](nsh-remote-features-validation.md)，最新回复/反应/Agent 共享文件/队列见 [新批次记录](nsh-remote-conversation-validation.md)。本页保留历史证据范围，不作为后续批次新通过项。

基线：`4c07bba49a097991f54db0cb327a3f5a241a28ae`，原目录 `nsh-rewrite` 分支。SDK 仍为锁定的 NSH 0.8.0，没有升级 SDK、改动全局模型/账户/代理或重启用户实例。官方只读源码 2.56.0；实际隔离 Host 为已安装的 2.57.2。下列协议兼容性来自实测，不以源码版本相近代替实测。

## 实际补齐的断点

此前成功连接只订阅 `hello.rev`，全新客户端会漏掉 Bot 与历史初始快照；RPC 返回与事件只显示类型后即被确认，没有可操作的远程聊天镜像。本批增加 `remote_chat.rs` 与 `remote_chat_ui.rs`：

- 显式连接后从 `since=0` 获取真实 catch-up；按认证电脑和 subscription ID 解析 `{id,ev}`。全部 catch-up 应用完成才提交 revision 并允许发送。
- Cloud 页可进入远程对话，显示远程 Bot 列表、Markdown 消息、多行输入、发送、停止与更早历史。实际动作只通过现有 Direct/Relay 加密 `RemoteRuntime` 执行，不向本机 HTTP 回退。
- 每个 RPC 关联原电脑、连接 epoch、Bot、原草稿；晚到回复不会清空其他 Bot 或新草稿。历史按 rev 合并，保留 entry/Bot 删除标记，旧历史不能复活删除内容。
- 电脑切换、退出、重配置、未登录、未同步和 resync 均阻止变更；未确认发送不会重放。断开保留只读内存快照，退出清空；超过 5000 个 entry 时禁用发送并要求重同步。
- 手机配对页每两秒刷新真实 Host 待审批状态；稳定的页面数据投影和静默自动刷新避免后台成功提示覆盖操作反馈。进入离线/未配置页面不自动发起注定失败的账号刷新。

协议依据：`official-electron/apps/desktop/src/renderer/store/bot-sync.ts` 的 hello/catch-up、bot/entry 版本合并与 resync；`official-electron/host/src/api/events.rs` 的远程 snapshot；`official-electron/host/src/remote/channel/pairing.rs` 的设备平台与批准流程。没有修改 `official-electron/` 或 `nshm/`。

## 证据分层

| 环节 | 本批证据 | 边界 |
|---|---|---|
| 账号配置与 OAuth 入口 | 既有配置/未配置 UI 回归通过；公开配置为 `nsh-client/account-config.json`，回调 `dev.codync.desktop.nsh://callback` | **没有真实 Clerk 登录、Keychain 会话写入、生产设备登记或账户认领** |
| 待批准请求自动出现 | 新 `RemotePairing.test.tsx` 先进入页面并等初始刷新结束；控制器随后才在隔离 Host 建立协议 peer 请求；不点刷新即可发现 | peer 是内存临时身份，wire platform `macos`，不是 iPhone |
| 原生批准入口 | `--target macos` 驱动真实按钮及 NSH 测试对话框的“确认”；隔离 Host 批准后设备列表增加，真实加密通道随即可用 | 测试框架代替用户选择确认；不是人工系统弹窗/实机扫码验收 |
| Direct 加密消息与客户端镜像 | `examples/remote-access-qa.rs --native`：未授权拒绝、待批准不授权、批准、加密 history/send、确定 ACP 回复、另一客户端消息的事件投影、重连补历史、撤销中断已有及新通道、删除自建 Bot/停止自建 Host | **真实 Host/真实加密/真实客户端镜像；确定 ACP，不是真实模型；没有登录后的完整远程聊天 UI E2E** |
| 私有 Relay | 现有 ignored `official_private_relay_pair_encrypted_rpc_events_and_revoke` 本批单独执行通过 | 自建隔离 Relay fixture，**不是生产 Cloud Relay 或手机网络互通** |
| 原有 Direct 协议回归 | existing ignored Direct 配对/加密 RPC/events/撤销测试通过 | 不将旧底层测试独自算作新 UI 完成；另有上述新镜像整合证据 |
| 离线远程页 | `RemoteAccess.test.tsx` headless/native：入口可达、输入保留、发送禁用 | 没有伪造 `SignedIn`、已连接电脑或消息响应 |
| 截图 | `.nsh/visual/remote-pairing-protocol-approved.png`、`remote-conversation-offline.png` | SDK 报 window-server 空图，使用进程内 native render 截图；未配对官方同状态图，无相似度分数 |

机器报告：`.nsh/validation-remote-chat/delivery-report.json`；分项日志、`protocol-report.json` 同目录。当前本批 Rust suite 为 49 passed / 3 ignored；两个 remote ignored tests 已另行显式执行，余下 ignore 未冒充通过。真实 Pi/系统 picker/general clipboard/多 Agent 专项没有重跑，不将上批成功计为本批新进展。

## 复现新整合测试

所有运行与构建使用 `tools/isolated-nsh.py`，临时 HOME/CODYNC_HOME；保留原 Rust 工具缓存。先编译 example，再运行产出的 executable，避免在运行中的 cargo 内嵌套 `nsh` 构建产生 target 锁死：

```sh
python3 tools/isolated-nsh.py cargo build -p nsh-app-codync-nsh --example remote-access-qa --message-format=json
# 从 compiler-artifact 的 executable 读取路径，不硬编码缓存目录：
python3 tools/isolated-nsh.py '<上一步 executable>' --native
```

`RemotePairing.test.tsx` 只应由该控制器运行：控制器持有生成的内存身份与独立 Host，并在 `PAIRING_PAGE_READY` 后制造请求。配对 capability 只存内存，不输出二维码/URL/秘密；测试结束删除临时 HOME 与 Bot、停止自建进程。公开六位核对码不等于配对授权 capability。

## 尚需用户明确授权与实际设备的下一步

具体入口已经可审阅：新包的「电脑与连接 → 账户」、手机配对、Cloud / Relay → 账户电脑连接 →「打开远程对话」。真实测试仍缺：

1. 明确选定可用于测试的账户/Host，并授权真实 OAuth、可能的 Keychain 会话写入及设备登记；本批没有该授权，不启动真实账号流程。公开 main 配置不可当作测试账户授权；NSH 回调需在服务端允许列表中实际验证。
2. 用户在系统浏览器完成登录，秘密只进入既有浏览器/Keychain 通道，不粘贴到聊天、终端日志或仓库。接着核对账号、登记设备与目标电脑公钥，再连接。
3. 真实手机在独立测试 Host 扫码；用户核对双方六位码、设备名、账户及将被移除设备后批准。再验证手机与桌面双向消息、附件、断线恢复和撤销。
4. 截至 2f6b2a1，生产 Cloud Relay 跨网、真实登录后的 connected 远程 UI 与远程附件/反应/审批/Agent/模型操作未验收；当时远程页只接文字/历史/停止。后续附件/审批/模型的协议与 native fixture 已推进，见新批次记录；真实模型审批触发与多 Agent 证据仍缺。

系统 picker/general clipboard 先前启动审批超时仍保留未验收。本批没有重试该卡片、改通道绕过审批或启动该交互工作台。新包通过 codesign 严格校验，并在临时 HOME/CODYNC_HOME 离线运行 20 秒后停止；这不涉及账号、picker 或剪贴板。自建进程窗口可枚举，但 WindowServer 截图工具返回无内容，未取得该新包的物理窗口截图，不能把 SDK 进程内截图提升为实拍。签名、二进制哈希与启动详情以机器报告为准。

仅审阅隔离离线包的准确命令（从仓库目录运行，退出后删除临时 HOME；不启动上述交互工作台）：

```sh
python3 tools/isolated-nsh.py "/Users/Henry/code/Codync/.nsh/out-remote-chat/Codync NSH.app/Contents/MacOS/CodyncNSH"
```

NSH 0.8.0 native 离线用例曾出现菜单关闭后首次点击未生效的时序不稳定；现等待 Host 状态确定，并给菜单关闭保留 350ms。最终 headless/native 均通过；保留该测试时序限制，不把早期失败抹去或计作服务阻断。

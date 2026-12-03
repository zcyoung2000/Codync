# NSH Runtime 远程功能 UI 接口

代码：`nshm/src/remote/runtime.rs` 和根 `nshm/src/lib.rs`。根导出 `RemoteRuntime`、`RemoteOperation`、`RemoteSnapshot`；其余类型在 `codync_nshm::remote::runtime`。`Runtime::remote() -> &RemoteRuntime` 返回可 clone 的 handle；`Runtime::snapshot().remote` 是同一个独立 worker 的当前状态。worker 启动时不会读 Keychain、token 或发网络请求，必须提交操作后才访问所需资源。默认 store 是独立 NSH Keychain；非 macOS 不回退到明文存储。

所有 `submit`、`snapshot`、`acknowledge`、`acknowledge_events`、`browser_opened` 都只做有界排队或短暂状态锁，不执行网络、磁盘或 Keychain IO。测试让 HTTP 服务停在未返回状态，验证 Snapshot 仍可读取。账号/Cloud/Channel 不占本机聊天/SSE 的 command worker。网络调用仍可能因系统 DNS 解析延迟而超过常规超时；不可在 UI 线程使用 `close_and_join()`。

## 操作与结果

```rust,ignore
use codync_nshm::RemoteOperation as Op;

let id = runtime.remote().submit(Op::RefreshLocal)?;
// UI 后续的正常刷新 tick：
let state = runtime.snapshot();
if let Some(reply) = state.remote.replies.get(&id) {
    // reply.succeeded / reply.error / reply.value 交给对应页面。
    // failure 可能发生在写入之后，先刷新实际状态，不自动重放。
    runtime.remote().acknowledge(id);
}
```

`submit(RemoteOperation) -> Result<u64, SubmitError>`；`SubmitError::{Busy,Closed}` 不代表操作已执行。正在排队/执行和未消费的结果总计最多 32 项。`pending: BTreeMap<u64,RemoteAction>` 表示未完成；`replies: BTreeMap<u64,RemoteReply>` 保留直到显式 `acknowledge(id)`，不静默丢结果，不重试 mutation。每个 `RemoteReply` 有 `id, action, succeeded, error:Option<String>, value:Option<Value>`。错误采用固定安全诊断，不输出服务端正文、凭证或 callback。

不要每个 render frame 提交请求。页面首次打开提交 `RefreshLocal`；之后只在可见时按约 1–2 秒轮询，并且前一次完成/确认后再发下一次。出现失败先显示诊断并刷新实际状态，不自动重复批准、加入账号或发送消息。

`RemoteSnapshot` 的公开字段：

| 字段 | 类型/用途 |
|---|---|
| `account_phase` | `AccountPhase::{Unconfigured,SignedOut,WaitingForBrowser,VerificationRequired,SignedIn}` |
| `user` | `Option<AccountUser>`：经 Clerk 验证的用户，包含公开身份/邮箱 |
| `browser` | `Option<BrowserPrompt {attempt:u64,url:String}>`：交系统浏览器的短期 capability |
| `sign_in_attempt` | `Option<u64>`：browser_opened 清 URL 后仍保留，供 native URL 回调投递 |
| `cloud` | `Option<CloudStatus>`：Host 实际启用、relay/owner/connected、加入账号影响等 |
| `pairing_offer` | `Option<PairingOffer>`：`pairing_url,urls,expires_at,short_code` |
| `pairing_requests` | `Vec<PairingRequest>`：完整审批上下文与六位码 |
| `devices` | `Vec<Value>`：官方 Host 原始公开设备记录 |
| `computers` | `Option<Value>`：官方 Cloud 电脑列表，UI 必须按官方 wire schema 解析 |
| `join_preview` | `Option<JoinPreview {user_id:String,names:Vec<String>}>` |
| `connected_computer` / `channel_route` | 已验证 Channel 的电脑 id / `Option<ChannelRoute::{Direct,Relay}>` |
| `channel_needs_resync` | 身份/帧/连接错误或消费者积压后必须显式重新连接并补拉 |
| `channel_events` | `BTreeMap<u64,ChannelEvent {sequence,computer_id,payload}>` |
| `pending` / `replies` | 操作进度与保留结果 |
| `notice` | worker 生命周期/事件错误诊断 |

Snapshot、BrowserPrompt、RemoteReply 的 Debug 均省略 URL capability、RPC payload、服务端返回与 Secret；不要把其公开字段手工展开到日志/分析事件。认证 token、JWT、私钥及 native callback 不进入 Snapshot；短期配对 URL 和浏览器 URL 因必须呈现给用户而存在于专用字段中，禁止持久化。工作线程空闲时自动清过期配对 URL；UI 也必须按 `expires_at` 判断到期，避免 worker 正在等待网络时还显示过期链接。

## 本机手机配对、设备及 Cloud

| `RemoteOperation` | 结果/要求 |
|---|---|
| `RefreshLocal` | 从同一个本机 Host 读 cloudStatus、pairingRequests、devices，三者全部成功后一次性发布状态 |
| `PairingOffer {short_code:bool}` | 发布 `pairing_offer`。普通二维码用 false；true 会登记 Cloud 短码 |
| `ClearPairingOffer` | 只清 UI 显示的 capability；官方 Host 没有撤销此 offer 的接口，原码仍按官方过期时间失效 |
| `DecidePairing {expected:PairingRequest,decision:PairingDecision}` | UI 展示六位码/移除列表后传入刚检查的完整对象；worker 重新拉取并严格比较、检查到期/phoneOnly/canJoin，然后才向 Host 批准/拒绝 |
| `RevokeDevice {key:String}` | 按用户选择撤销公开设备 key，并刷新设备列表 |
| `SetCloud {enabled:bool}` | 必须由用户明确切换，先显示 cloud.joins_account_on_enable/owner 的影响 |
| `SetRelay {url:String,token:Option<Secret>}` | None 保留 registration token；Some(空 Secret) 清除；URL 为安全 HTTPS 或明确 loopback |

手机监听范围单独用已有 `Runtime::set_host_bind(HostBind)`，不是 RemoteOperation。必须展示 `remote::lifecycle::PHONE_ACCESS_CONFIRMATION` 才启用 `PhoneAllInterfaces`。默认回环、不接管外部服务、恢复回环及 LAN 普通 API 返回 401 的行为见主文档。

## 登录、Cloud 与加入账号

1. UI 构造 `AccountConfig::new(publishable_key,cloud_url,callback_url,bundle_id)`，提交 `ConfigureAccount(config)`。这只配置状态，不读账户或 Keychain。必须使用 NSH 自己注册的 callback/bundle identity，不能抢占官方 app scheme。
2. 要恢复先前保存会话，显式提交 `RestoreAccount`。无保存会话时是 SignedOut；503/网络中断保留凭证，只有确认的 Clerk 401/403/404 才清理。
3. 用户选择提供商后提交 `BeginSignIn(Provider::{Apple,Google,GitHub})`。已登录时需先明确 SignOut。成功后把 `browser.url` 交 OS 浏览器；OS 接受后调用 `browser_opened(browser.attempt)` 清 URL，不取消等待。
4. NSH 收到本应用自己的 native URL event 后，读取 `snapshot.remote.sign_in_attempt`，提交 `FinishSignIn {attempt,callback:Secret::new(url)}`。callback 只进命令，不进入界面状态/日志；worker 用当前 Clerk resource/nonce 校验。过时/不属于当前尝试的回调被忽略。
5. `SignedIn` 才显示登录完成；`VerificationRequired` 表示仍需官方账号验证/资料步骤，本轮没有相应补充资料 UI，不能当成功。
6. 关闭登录等待用 `CancelSignIn`。退出账号用 `SignOut`，它先停止当前 Channel，撤销本设备，再删本设备 identity/Clerk session；网络失败可见，不自动删掉别的设备。
7. Cloud 操作：`RegisterDevice {name:String}`、`RefreshComputers`。注册使用真实运行平台（macos/windows/linux），签名身份留在 worker/Keychain。
8. 本机 Host 加入此账号：`PreviewJoin` → 显示 `join_preview.user_id/names` → 用户确认 → `ClaimLocalHost {expected:JoinPreview}`。worker 重新核对账号与移除列表，再按官方 claim 流程操作；拒绝静默转移其他账号或不同 Cloud。

正式 Clerk callback allowlist、macOS URL handler 及正式账号登录仍需主 UI/配置任务完成。本桥接没有读取正式配置或使用真实用户账户验证。

## 加密 Channel 与事件

本桥接支持已登录账号的设备 identity，未加入账号的 QR 设备身份流程仍只在低层 Channel API/隔离测试提供。不要为跳过登录而换成临时 identity 连已有设备。

- 可信电脑列表/经核实的 QR 提供 `id/signKey`，用 `PinnedComputer::new(id,sign_key)` 校验绑定；不得信任任意网页给出的 key，也不因校验失败改用新 key。
- 提交 `ConnectDirect {computer,base:String}` 或 `ConnectRelay {computer}`。Relay 使用当前账号配置的 Cloud。连接会验证固定 Host key，发送加密只读 hello，通过才发布 Connected；没有自动 route/key fallback。
- `ChannelCall {method:String,body:Value}` 发出一次官方加密 RPC，结果在 reply.value。失败可能是“已发出但回复丢失”，不自动重放。Host 会继续检查 local-only 方法及设备许可。
- `SubscribeEvents {since:i64}` 的 reply.value 包含 subscriptionId。后台 worker 即使没有 UI 操作也泵 Channel、发送准确 Relay ping；健康空闲超时不会关闭通道，坏签名/帧/新 presence 会使它关闭。
- 按 `channel_events` 的 sequence 应用 payload，核对 computer_id，保存官方 events revision 后再 `acknowledge_events(through_sequence)`。sequence 是本 worker 投递序号，不是官方 revision，不能用它作 since。
- 队列最多 128 个未确认事件，满时关闭并标记 needs_resync；不静默覆盖事件。连接新电脑前必须处理/确认已有事件，避免旧电脑事件混入。UI 保留已应用的官方 revision，再显式重连/补拉。
- `Disconnect` 显式断开，旧未消费事件仍需确认。Runtime 退出时 close 标记会停止 worker；有界网络调用收尾后清 capability。`close_and_join()` 供测试或非 UI 的受控退出等待使用。

主聊天页的 API/SSE 仍走本机 Host；目前这个 RemoteRuntime 提供真实独立 Channel 操作入口，没有偷偷把本机 Runtime 的所有 API 改路由。完整远程电脑选择/聊天切换、mailbox/push/TURN、休眠恢复仍需后续实现。

## 本轮验证

`cargo test -p codync-nshm --test remote_security`：8 passed，其中两个新增 Runtime 测试覆盖网络等待时 Snapshot 不阻塞、新鲜配对上下文才允许批准、32 个待处理/保留结果的队列上限、Debug 不泄露 capability/认证材料、旧 callback 不触网、浏览器 URL 确认后 attempt 保留、经验证用户/签名 Cloud 列表、真实签名握手/加密 RPC/订阅事件、空闲保持、断线不重发 mutation、测试线程全部 close_and_join。

两个显式官方 Host 直连/私有 Relay E2E 现在都通过 RemoteRuntime 桥接完成桌面 PairingOffer/Refresh/Decline/PhoneOnly/Revoke，再由测试 Rust 手机 Channel 验证权限与消息往返。它们不是 iPhone 实机测试，也没有登录真实 Clerk/Cloud 账号。主文档列有精确运行命令和完整验证边界。

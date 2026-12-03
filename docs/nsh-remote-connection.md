# NSH 账号、手机配对与加密连接（阶段交付）

基线：`official-electron/` 2.56.0，commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b`。本轮只实现独立 Rust 连接层和少量 Host 生命周期接口；原版 Host/官方快照保持原样。主 UI 线程负责 `nsh-client/` 的集成和打包，本文不宣称其最终 UI 已验收，也不宣称真实 iPhone 或正式账号登录已经验证。

## 已实现的接口与边界

| 模块 | 具体行为 | 验证边界 |
|---|---|---|
| `nshm/src/remote/host.rs` | `LocalHost` 调用真实 `cloudStatus`、`pairing`、`pairingRequests`、显式 `decidePairing`、`devices`、撤销设备、Cloud/私有 Relay 设置、账号准入请求与 claim 预览 | 直连及私有 Relay 的隔离官方 Host 测试 |
| `account.rs` | Clerk native API，Apple/Google/GitHub 登录发起，浏览器 URL、当前尝试回调复核、可转移 signup、会话恢复、取 JWT、登出时撤销本设备 | 本机 fake Clerk/Cloud HTTP 服务；没有登录真实账号 |
| `secrets.rs` | 单独的 NSH Keychain service `dev.codync.desktop.nsh.accounts.v1`，无明文回退；Secret Debug 脱敏；测试内存存储 | macOS 编译通过；未打开用户 Keychain，未做真实持久化验收 |
| `cloud.rs` | 每账号 Ed25519 身份；`Codync-Sig` 对实际 authority/path/body 签名；设备登记、电脑列表、显式本机 Host claim、撤销本设备 | 官方向量、fake HTTP 签名/撤销测试；正式 Cloud claim 未验证 |
| `channel.rs` | 官方 v1 pin Host 的 Ed25519/X25519/HKDF 握手；ChaCha20-Poly1305 帧；严格计数/重放拒绝；分块/大小上限；RPC、events/cancel；直连或签名 Relay WebSocket；Relay ping；presence 变化后要求新通道 | 官方向量、fake heartbeat/presence，以及真正官方 Host + 私有 Relay 的隔离测试 |
| `runtime.rs` + `Runtime::remote()` / `Snapshot.remote` | 独立非阻塞 worker、账号浏览器/回调、配对/Cloud/设备状态、加密 RPC/事件结果、确认内容复核与有界队列 | fake Clerk/Cloud + 签名加密 fake Host；配对/拒绝/批准/撤销经此桥接重跑官方 Host direct/relay E2E |
| `lifecycle.rs` + `nshm/src/lib.rs` | 默认回环；用户显式确认后才能切换本客户端拥有的 Host 到所有 IPv4 接口；关闭时重启恢复回环；不接管外部 Host；选择不跨应用重启保存 | 隔离官方 Host 生命周期、LAN HTTP/SSE 拒绝、恢复回环测试 |

官方纯密码学代码通过 Rust `#[path]` 直接编入，引用的是只读 `official-electron/host/src/remote/crypto.rs`，不是新建另一份 Host 业务实现。原版向量测试一起执行。模块带 `#[rustfmt::skip]`，防止 workspace 格式化递归改写官方文件。构建源码需要保留这份固定快照；编译后的 app 不需要运行时读取该文件。

## UI 集成契约

所有 `remote` 网络调用都是 blocking，原生 UI 应使用已实现的 `Runtime::remote().submit(RemoteOperation)`，再消费 `Runtime::snapshot().remote`；它们在独立 worker 执行，不占聊天/SSE worker。精确字段、消费/确认与登录 URL 接收契约见 [nsh-remote-runtime-ui.md](nsh-remote-runtime-ui.md)。下文是低层协议接口说明，UI 不应直接调用低层 blocking 方法。

手机配对流程：

1. `LocalHost::from_env()` 读取显式本机连接配置；其 token 来源依次为 `CODYNC_TOKEN`、`CODYNC_TOKEN_FILE`、`CODYNC_HOME/token`、`~/.codync/token`。只接受字面 loopback 地址，拒绝重定向、URL 凭证与非根路径。
2. `pairing(false)` 返回官方生成的 `PairingOffer { pairing_url, urls, expires_at, short_code }`。二维码或复制链接都使用 `pairing_url`，不要在日志/分析事件记录这个短期配对能力。`false` 不触发短码 Cloud 登记。
3. 轮询 `pairing_requests()` 或监听官方仅本机可见的 `pairingRequests` 事件。展示设备名、平台、邮箱（如有）、`code`、`removes`、到期状态。必须让用户对照手机六位码。
4. 只按用户操作调用 `decide_pairing(id, PairingDecision::{Decline,PhoneOnly,JoinAccount})`。不要根据收到请求自动批准。`PhoneOnly` 和 `JoinAccount` 都显式传 `join`，避免 Host 的缺省语义无意改变账号归属。按钮必须按 `phone_only` / `can_join` 是否允许显示。加入账号可能移除 `removes` 中的现有设备，确认框须说明。
5. 查看 `devices()`，撤销调用 `revoke_device(key)`。Host 在每个请求重新检查设备许可，现有通道也会被关闭。

监听控制：

- 根 crate 导出 `HostBind::{Loopback,PhoneAllInterfaces}`，`Runtime::set_host_bind(mode)` 只处理这个 Runtime 拥有的子进程。`Snapshot.host_owned` 和 `Snapshot.host_bind: Option<HostBind>` 用于显示状态。外部 Host 的 bind 不能从这里推定，`None` 表示未知/未拥有。
- `Runtime::start_host()` 默认仍为 Loopback。手机 Wi-Fi/Tailscale 直连要求显式调用 `set_host_bind(PhoneAllInterfaces)`；此前必须展示 `remote::lifecycle::PHONE_ACCESS_CONFIRMATION`，说明重启可能中断任务、所有接口范围、关闭动作和本次选择不保存。
- 官方 Host 2.56.0 仅允许 `127.0.0.1` 或 `0.0.0.0`，不能选择某个具体网卡；本实现不改 Host 以伪造该能力。所有接口模式仍保留官方“非回环普通 HTTP/SSE 一律拒绝”规则，远程业务走已配对的加密 `/channel`。
- `set_host_bind(Loopback)` 重启自己拥有的子 Host 恢复回环；退出 Runtime 会停止自己的子进程。若连接的是外部 Host，启动/切换/停止均不接管或终止它。
- 启动配置 URL 必须与 `CODYNC_PORT` 对应同一回环端口，避免检查一个服务却在另一端口新开进程。

账号流程：

```rust,ignore
let config = AccountConfig::new(
    publishable_key, cloud_url,
    "dev.codync.desktop.nsh://callback", "dev.codync.desktop.nsh",
)?;
let mut account = AccountSession::new(config, Arc::new(MacKeychain))?;
account.restore()?;
let browser = account.begin_sign_in(Provider::GitHub)?;
// Native UI: open browser.url through the OS browser; retain browser.attempt.
// Deliver only the native URL event to finish_callback(browser.attempt, url).
// CallbackOutcome::Ignored leaves the browser wait alive; VerificationRequired is not success.
let cloud = account.cloud_client()?;
cloud.register_device(device_name, "macos")?;
let computers = cloud.computers()?;
```

正式 Clerk 必须允许这个 NSH app 自己的 callback/bundle identity，NSH/macOS 也需要独立 scheme 的接收桥。本轮没有替用户修改服务端配置，没有抢占官方 `com.pokai.Codync://callback`，没有使用真实 publishable key/session。未获准的 callback 不能靠改成官方 scheme 绕过。额外 2FA/账号资料步骤只返回 `VerificationRequired`，尚无交互编辑 UI。

本机电脑加入账号：先显示 `join_would_remove(user_id)` 并取得用户明确选择，启用官方 Cloud 后调用 `cloud.claim_local_host(&host,user_id)`；它按 `POST /v1/claims → Host claimSign → POST /v1/claims/{id}/complete` 完成，拒绝自动搬离另一个账号、拒绝 Host 与账号使用不同 Cloud。账号登录本身不授予远程电脑许可。交互式账号 access-request/SAS 向导、Cloud computer 创建/管理不在本轮 UI 交付内。

远程 Channel 通过 `PinnedComputer::new(id,sign_key)` 固定身份，来源必须是已核实 QR 或可信账号电脑列表。`Channel::direct` / `Channel::relay` 失败不自动降级；尤其签名异常必须停止。断线重新创建 Channel，events 使用保存 revision 补拉；不要因未收到 mutation 回包自动重放该操作。独立 RemoteRuntime 已实现 Channel 连接、RPC、订阅和后台心跳/事件泵；根 Runtime 的本机聊天 API 仍未整合成远程电脑切换/缓存路由。离线 mailbox、push、屏幕/TURN 和完整休眠自动重连也未实现。

## 可执行隔离验证

从 `/Users/Henry/code/Codync` 执行。测试服务与身份只存在于临时目录，Host analytics 在创建临时数据库时已关闭；测试子进程清空继承环境，Cloud 指向临时 relay 或关闭。所有测试进程结束后 kill/wait 并移除临时目录。没有真实 Agent 凭证，发送测试使用 `/usr/bin/false` 的假 Agent，只证明消息加密和 Host 接收，不证明 Agent 回复。

```sh
# 单元/协议向量 + fake Clerk/Cloud 安全测试
cargo test -p codync-nshm remote::
cargo test -p codync-nshm --test remote_security

# 复制官方私有 relay 到 ignored target/；npm 不写官方目录
python3 tools/prepare_remote_relay_fixture.py
npm ci --prefix target/remote-relay-fixture --ignore-scripts --no-audit --no-fund

# 真正官方 Host + 原版临时 private-relay 的加密协议往返
CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host \
  cargo test -p codync-nshm --test remote_e2e -- --ignored --nocapture --test-threads=1

# 显式测试临时 Host 的所有接口模式和恢复回环（需要本机物理网卡）
CODYNC_TEST_HOST_BIN=/opt/homebrew/bin/codync-host \
  cargo test -p codync-nshm \
  official_host_bind_is_explicit_reversible_and_external_hosts_are_not_taken_over \
  -- --ignored --nocapture

cargo fmt --all -- --check
env -u CODYNC_TOKEN -u CODYNC_TOKEN_FILE CODYNC_CLOUD=off cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
git -C official-electron status --short
```

macOS 当前已通过：8 个 remote unit/vector tests、8 个 fake HTTP/Runtime security tests、2 个隔离 direct/relay E2E、1 个显式生命周期测试。最终 `cargo fmt --all -- --check`、`cargo check --workspace`、`cargo clippy --workspace --all-targets -- -D warnings` 均通过；`env -u CODYNC_TOKEN -u CODYNC_TOKEN_FILE CODYNC_CLOUD=off cargo test --workspace` 为 29 passed / 3 ignored。这 3 个 ignored 已用上方显式命令独立运行通过（direct/relay 2 passed、lifecycle 1 passed）。普通 workspace 测试将这三个有实际服务/监听的 E2E 标为 ignored，必须用以上命令显式跑；不能把 ignored 计为执行通过。测试 Host 为 `/opt/homebrew/bin/codync-host` 2.56.0，Node 为 26.13.1。

安全测试覆盖：当前与旧回调隔离、错误/重复 nonce、不接受的 token/client 不落盘、恢复时 503 保留 token 而 401 清除、登出只撤销自己设备并轮换本地身份、签名覆盖实际 HTTP body/authority、HTTP 重定向拒绝、账号私钥独立、官方签名向量、重放/错误 Host 签名失败、精确 relay ping 字符串和 presence 使旧通道失效。

隔离协议 E2E 的桌面配对/拒绝/批准/撤销操作现已改用 UI-facing RemoteRuntime worker 再跑通过，手机侧仍是测试 Rust Channel 客户端。覆盖：未配对拒绝 → 配对请求不自动授权 → 显式拒绝无设备许可 → 重新配对/六位码一致/显式批准 → 加密 hello、拒绝本机专用 API、events catch-up、createBot/send/本机 history 核对 → 撤销设备/断开旧通道/拒绝新连接；直连与私有 relay 都执行。

生命周期 E2E 覆盖：默认 `127.0.0.1`，显式重启 `0.0.0.0`，loopback API 成功、实际 LAN 地址 `/health` 成功但 `/api/hello` 和 `/events` 即使带有效临时 token 也返回 **401**（官方行为，不是 403），第二客户端不得接管/停止它，恢复回环后 LAN listener 不可达。

## 手机人工演示步骤（仍需用户实机执行）

1. 准备官方 Codync iPhone app、同一 Wi-Fi/Tailscale 网络、官方 2.56.0 Host。使用 NSH 自己管理的 Host 或用户明确指定的演示 Host；不要停止用户已有 Host/复用其数据做 QA。首次示范推荐单独的 `CODYNC_HOME`、空闲端口与 `CODYNC_TOKEN_FILE`。
2. 在已集成的新 NSH UI 中选择启用手机直连并确认监听范围/重启；若该窗口连接的是外部 Host，提示由用户管理原 Host 的 bind，不自动接管。
3. 显示新的配对链接/二维码，手机扫描或在配对页粘贴；桌面展示请求后对照手机六位码。要只做同网互通，选择“仅手机配对”（该请求必须允许 `phoneOnly`）。正式联网 relay/加入手机账号需要手机自身已完成官方登录，以及有效官方 Cloud 配置/证书，按 UI 明示后再选加入账号。
4. 手机查看测试 Bot、发送测试消息，确认桌面/手机事件同步；真 Agent 回复需要单独配置测试 Agent，这不在本轮已验证范围内。
5. 撤销该测试设备应使手机失去访问；关闭手机直连恢复回环。不要把一次配对链接发布到日志或聊天。

CLI 备用入口：`cargo run -p codync-nshm --example remote_control -- --help`，此命令只显示帮助，不读取 token。`pairing`、`requests`、`decide <id> <六位码> phone|join|deny`、`devices`、`revoke <public-key>`、`status` 和 Cloud/Relay 显式控制均走相同 LocalHost 接口；它不会启动/接管 Host。Relay token 只接受安全存储管道输入，不接受参数。

正式账号/正式 Cloud、外网部署/公网 TLS、真实 iPhone、macOS Keychain 实际保存和 native URL 回调 UI、不同平台编译/权限/防火墙仍未验收。私有 Relay 不提供官方账号、TURN、routine hooks 或推送服务，不能把私有 Relay 测试写成正式 Cloud account 测试。

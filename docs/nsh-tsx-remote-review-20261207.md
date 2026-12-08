# Remote 冻结交付静态审查，2026-12-07

结论：前置冻结材料齐全，独立哈希和离线顺序重建通过；初始化增量的构造、配置与激活边界在源码上符合新契约。当前产品仍使用明确不可用的 Remote adapter；本轮未应用任何 native 补丁、未编写或激活 Remote 产品接线。没有运行编译、Clippy、Remote 测试、QuickJS、UI、认证或网络操作。这是静态可审阅结论，不是 Remote 可用结论。

工作分支为 `codync/nsh-tsx`。native 修改权仍归桥线程。本轮仅写审查材料与状态文档，不 commit/push/merge，不改正常 Git index，不读取凭据。

## 独立材料与依赖核对

已收取之前启动的第二次离线审计进程，退出码为 0。第一版审计器曾把历史 skeleton 必需的根配置路径误判为越界而停止；修正的是审计器的路径规则，没有改交付补丁，也没有运行 native。没有第三次重跑。

完整逐文件结果保存在 [remote-frozen-static-review-20261207.json](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/remote-frozen-static-review-20261207.json)，审计器为 [review-remote-frozen.mjs](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/review-remote-frozen.mjs)。审计使用临时 `GIT_INDEX_FILE`，结束后删除临时 index；没有在工作树或正常 index 应用补丁。重建产生 Git blob/tree 对象，不产生 commit。

| 顺序 | 冻结输入 | SHA-256 | 精确结果 tree |
| --- | --- | --- | --- |
| 1 | [skeleton.baseline.patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-feature-delivery/skeleton.baseline.patch) | `875cc2a96457e54b49fd82cf3ea5ebb866b888215ccac0725b224c76e92b70ff` | `aac809686390cb0eef43e5ad7c33b01bb9c294a0` |
| 2 | [native.complete.patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-feature-delivery/native.complete.patch) | `69945d8da18af9eba270a8bb0cd2aa868bbab07af15d3acd0753a5ee57b32e0d` | `a9616acf44afa7aa2984d782281e2d80f530c176` |
| 3 | [native-chat.increment.patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-chat-delivery/native-chat.increment.patch) | `b7b7c9e816b14bf0507f50484527d880056a8444d64cfa53668a8fefe43c6b38` | `862df7afdd48cdc0c855178ad283340e532e835b` |
| 4 | [native-remote.candidate.patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-adapter-delivery/native-remote.candidate.patch) | `64e5fccfb76e837b98cecd24707e3a39c75bda962662ce18bde57865e96c4249` | `6ff61874ebb19ca937cba4c2e6bf64c97c18b17d` |
| 5 | [native-remote-initialization.increment.patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/native-remote-initialization.increment.patch) | `dbe9a7caa2234eeb0963ca25618836c9f82e5a448006567be4d3918f98dd2859` | `0f4e90f128685b11f3cd37175c16fd4aa9b4d7c9` |

从原始 HEAD `e8d854a557babc74d00760ddf9f336c1b9678c96` 的 tree `d5fff89fd83cc64950f46a80e2ddfe8f0f6f4d27` 开始顺序重建。每阶段 patch 哈希、适用 tree、实际应用结果 tree 均匹配；Session/chat/Remote/初始化四阶段分别逐项核对 32/14/13/7 个路径的前后 SHA-256 与完整变更路径集合。初始化阶段另核对 60 个未改 native/根构建输入不变。

Remote 两包 `SHA256SUMS` 的 15 项、父候选六份原始检查/测试日志、24 项协议/官方源码证据哈希均匹配。初始化文档 snapshot 与重建 tree 中对应内容相同。公开构建配置 SHA 为 `1475c007d740ed6218cfa6e443272d9d0f7a8d961c95bf2c36c0d1b58a151b43`，其公开 key 与 native 固定摘要相符；未输出 key。当前 manifest 的 app ID/scheme 也相符。

当前集成树只含已接纳的聊天阶段。Remote 候选 13 个路径的当前状态均匹配其聊天基线；直接对当前树应用初始化增量则有五个前置状态不符：父 Remote 契约、extension lib、remote_session、remote bridge、remote mod。另两个路径在基线与本地都尚不存在。完整路径与必需/实际哈希见 JSON 的 `initBaselineComparedWithCurrentChat`。因此不能跳过第 4 阶段。审计前后正常 index 哈希相同，53 个当前 owned native 文件字节不变。

## 已核实的真实契约

依据 [初始化 HANDOFF](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/HANDOFF.md)、[初始化 snapshot](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/remote-initialization.snapshot.md)、[manifest](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/manifest.json) 和独立重建的最终源码：

- `new RemoteSession()` 只创建内存 Lifecycle/Mutex。`configureRemote(body)` 做同步纯校验，精确接收五个必填字符串 `environment/clerkPublishableKey/cloudURL/callbackScheme/bundleId`；预算 4 KiB、拒绝额外字段。`AccountConfig::new` 只解码/校验公开 key 和 URL，没有恢复凭据或联网。
- native 固定环境 `main`、构建 key 摘要、Cloud origin `https://api.codync.dev`、两个 app 身份 `dev.codync.desktop.nsh`。Cloud 仅接受契约列出的四种等价完整拼写。没有旧账户配置环境变量 fallback，也没有 Host/用户覆盖。
- 只有显式 `startRemote()` 调用 backend 创建有界 worker。此后才可能创建私有状态目录、访问安全存储、恢复账户、读取本机 Host token、刷新 Host/Cloud。返回 `active:true` 仅说明 worker 已激活，不证明服务已 ready。初始化失败由 poll 暴露，不自动重试。
- 未启动的 poll 有 `scope:null/starting:false/active:false`。启动中、初始化故障、身份转换封锁也可能出现 null scope；签出完成但已初始化时具有有效独立 scope。配置不会制造 scope，选 Bot 不改变 Remote 身份。
- `readRemote` 返回 `{scope,value}`；mutation 返回原 scope、id、真实 outcome 与可选 nextScope。同步 admission 对身份动作立即清旧 public scope；终态回执仍归旧 scope。`acknowledge({expectedScope,originalScope,receiptId})` 只删除精确 terminal metadata，Unknown/pending 不可 ACK。原生上限为 32 个 retained receipt。
- 完整 callback URI 为 `dev.codync.desktop.nsh://callback`。原生校验准确 target、长度、唯一 decoded nonce 与预算，之后仍核当前 attempt/resource/token/Clerk 响应。形状合格不等于登录成功。
- close 是永久终止：清配置、同步失效 scope、通知 worker 退出，不在引擎线程 join，也不重放不确定动作。结束仍受已有 HTTP/deadline 约束。

旧文档中“没有 configureRemote、构造即启动 worker、账户配置来自环境变量”准确描述上一 Remote 候选；本初始化增量确实改变了这些行为。当前产品尚未集成两包，因此也不能把新候选导出当成当前运行能力。

## 与现有 TSX 的精确缺口

| 位置 | 当前事实 | 最小接线要求 / 影响 |
| --- | --- | --- |
| [app/remote.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/remote.ts) 与 [App.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/App.tsx) | 没有 RemoteSession import、实例、公开配置 import、poll 或 listener；使用 unavailableRemote | 将来由应用持有单个独立生命周期，显式列出五字段配置；configure 与 activate 分离。此次不生成一个引用未集成导出的 adapter |
| [RemoteClient](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/remote/contract.ts) | 只有 tracked scope/revision、五种 read 和 typed mutation；没有生命周期状态或 ACK 方法 | app service 保存 configured/active/starting/closed/error/locked/receipts；不必把 native 方法直接扩散给页面。read 不自增 revision，不能依赖 selectedBot/Chat epoch/Host online 作统一门控 |
| [RemotePage](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/remote/RemotePage.tsx) | 未传 unavailable 时，所有 null scope 都显示“正在初始化” | 先区分未启动、启动中、失败、关闭和 Unknown 封锁；否则无 worker 或已失败会永久呈现初始化。继续保留产品 unavailable 门控 |
| [RemoteController](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/remote/controller.ts) | per-client WeakMap 保留本进程锁，但不恢复原生 retained receipt、没有 ACK 消费协议；scope=null 时 Workspace 卸载 | app adapter 必须持有原操作和旧 scope 结果，恢复 pending/Unknown；身份 admission 后立即同步 poll 并通知 tracked scope，不能等定时器。原 Promise/旧回执不改绑新 scope；只有验证 nextScope 才允许更新新投影 |
| 同一回执链路 | controller 在 terminal 后释放本机锁，原生回执仍需独立消费 | 先保存/交付确认结果，再以当前授权 scope 加原 scope/id ACK；失败 ACK 不能重新执行原动作。未加该链路最多 32 个终态后会拒绝新 mutation。普通刷新不清 Unknown；scope=null 的封锁仍需展示安全元数据 |
| [system.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/remote/system.ts) 与 [model.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/remote/model.ts) | listener 使用真实 UrlScheme.on，尚未在产品安装；本地 callback filter 比原生宽松 | 经明确解决激活验收后，在登录前安装一个应用级 listener，捕获当前 waiting attempt/scope；原生继续最终校验。冷启动没有当前 attempt 时不恢复浏览器流程；不把本地正则当身份校验 |

应用 teardown 顺序应为 unsubscribe callback → 停 poll/失效消费者 → close → 框架 dispose。不能在切页时销毁 RemoteSession，也不能重建实例解除 Unknown。临时登录 URL/nonce/配对链接不进入 app 持久层、日志、overview 或 receipt；丢失一次性能力不从回执中伪造重建。

官方依据也已实读：[NSH v0.8.0 UrlScheme](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/crates/nsh-core/src/runtime/url_scheme.rs) 返回 disposer、无 listener 时最多保留 16 条未听 URL，并明确 URL 不可信；[官方 Electron account.ts](/Users/Henry/code/Codync/official-electron/apps/desktop/src/main/account.ts) 的 browserSignIn 核当前 attempt 和 Clerk sign-in resource/nonce。没有执行这些系统或网络动作。

## 验证边界与待处理问题

静态发现一项测试区分力缺口：新增 `configuration_refuses_unknown_fields_foreign_identity_and_alternate_key` 的额外字段/身份变体都从错误 public key 的对象派生。即使以后全部 assert 通过，也不能独立证明这些变体因额外字段或身份而拒绝；无条件拒绝或仅 key 校验也能让这些负例通过。生产源码确有 deny_unknown_fields 和各身份比较，此问题针对测试证据。由 native owner 后续基于有效固定配置建立正例，再逐项只改一个条件；本轮没有修改或运行该测试。定位见 [初始化 patch](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/native-remote-initialization.increment.patch)。

[桥 verification](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/native-remote-init-delivery/verification.json) 只记录重建、pin 比较、fmt/diff；新增三个边界测试执行数为 0。此次独立核对重建/哈希，不重跑它的 fmt 或测试，也不把空日志当编译证据。

继承两条停止方向：统一 check 已在第 3 次失败后停止；Remote runtime 共三次，依次为编译失败、旧候选 9/9、扩至 14 项后 WouldBlock/析构 panic 中止。原始日志哈希已匹配并读到相应结果；其后 socket/析构静态修正没有绿色复验。最新配置/声明/关闭/回调/Cloud/preview/signOut 没有新编译或运行通过证据。

剩余假设：新导出可由当前 NSH 宏生成正确声明；Promise admission/同步 scope 刷新在 QuickJS 中符合接线要求；平台 listener、关闭和最终 Remote 行为按设计执行。这些不是本轮已证事实。SSH 全链路、QR 绘制、generic Unknown reconciliation 和跨进程浏览器登录恢复仍未实现或未验收。

两个不同后续方向：继续静态准备生命周期/回执/状态适配，并保持入口禁用；或在明确解决熔断规则后安排获准的独立 TSX 协议 fixture 与运行验收。第二条目前没有执行授权，不能更换工具、过滤器或线程代跑第四次。此报告不自动触发任一方向，不解除既有停止条件。

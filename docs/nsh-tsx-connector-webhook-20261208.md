# Connector 源配置 / 本地 OAuth / Routine Webhook 整合

本阶段已审入准确冻结 native 增量，并接入生产 TSX/store。独立 QuickJS/macOS 夹具为十三个不同用例提供了通过证据；**不是最终整套通过，也不是新 native、真实 Host、OAuth 登录或 Webhook 服务验收**。工作保留在既有 `codync/nsh-tsx` worktree，无 commit/push/merge，普通 index 未改，Remote 继续禁用。

## 冻结增量及边界

已独立核对补丁 SHA-256 `34b9a21de4b5246dfefe4ad9d8a583b9f5dbe013c875ce5941a889bd3043180a`、七项前置补丁、68 个 native 基线文件、十个变更路径及官方来源。以临时 index 审查和重建后，仅把冻结补丁十路径差异应用到当前树：`43f00b383437c4029ba2acbbcea5597b685a5bf5` → `4295b0cce6abfa9ae86680e9a105dfa56afb2ee7`。没有复制桥的活动源码或手工改其独占目录。详见 [集成清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-webhook-native-integration.json) 与 [冻结契约](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/e5edd147-6819-4388-bfcd-748106e69d6c/.nsh/worktrees/native-feature-seam-20261207/.nsh/native-connector-webhook-delivery/CONTRACT.md)。

桥曾误跑一次已冻结 `cargo check -p codync-nshm --lib --locked`，只有接续记录 exit 0、没有原始日志，且早于后续 native 改动。集成清单保留这一偏差；不算最终证据，不恢复任何预算。本阶段 native 编译和测试执行均为零，桥新增八项测试仍未运行。

## 实际接线

- [store.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/store.ts) 的配置编辑只接受原 Session、request ID、generation、extensions scope、connector ID 和 canonical 公开对象；admission 不是保存成功。已知终态 ACK 被拒绝则转 Unknown 并保留封锁，Unknown 不 ACK、不靠列表刷新或重挂载解锁。100 秒 native 操作采用 110 秒 TSX 等待上限。
- [源编辑器](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/ConnectorSourceEditor.tsx) 提供名称/说明、命令或 URL、显式 args 和只写 env/header 变更。缺失旧值不会伪装成空值。`args:null` 保留、`[]` 清空；map 的 null 删除键。改变 URL 必须明确提交 headers；源类型互斥及字节预算在 [source.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/source.ts) 预检。界面没有配置值 readback。保存确认后列表刷新异常只提示刷新，不会自动再保存。
- [ConnectorSignIn.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/ConnectorSignIn.tsx) 经专用 `Session.connectorOauth` 接收一次性 URL/device code，明确只代表流程开始。用户显式点击才通过 NSH `openUrl` 打开页面，回调归 Host，无 app state/code 透传。敏感值不进入 store 的 retained receipt；关闭、切身份或消费者丢失后不重放。项目 openUrl capability 补入 http scheme，以容纳契约允许的 loopback HTTP；消费入口仍只接受 HTTPS/loopback HTTP 并拒绝用户信息/片段，没有放宽到普通 HTTP 登录链接。此 capability 修改及真实 URL 打开未运行验收，测试没有点击真实 URL。
- [ExtensionsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/ExtensionsPage.tsx) 按官方 `auth==='signedOut' || canSignIn` 提供登录入口。已有 OAuth 配置时 `canSignIn` 可能为 false，不能因此隐藏登录；Authorization 的写入保护按实际 signedIn/signedOut 判断，不能把可从 token 切换到 OAuth 的 `canSignIn:true,auth:none` 当成已由 OAuth 管理。编辑/OAuth 与安装/移除共享 extensions 封锁，新 add/import 禁用接线已写但 Unknown 页面验收尚未到达。
- [RoutineWebhookPanel.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/routines/RoutineWebhookPanel.tsx) 提供读取、显隐及显式确认后的密钥轮换。store 先读取真实已保存 routines，再核原 Bot、主聊天、webhook/event 资格与两种 generation。返回凭据仅交原窗口，未交付或错身份则 Unknown；此通道无 command ACK。窗口关闭即清凭据，Unknown 的本机锁跨窗口保留；没有通用原生恢复台账或自动重读/轮换。

## 官方事实与测试隔离

官方 [Connector.public](/Users/Henry/code/Codync/official-electron/host/src/market/mod.rs)、[MarketplaceView](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/marketplace/MarketplaceView.tsx)、[remote_update](/Users/Henry/code/Codync/official-electron/host/src/market/remote_update.rs) 支持上述 auth 与配置语义。NSH 使用已固定 v0.8.0 的 [测试文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/testing-and-trace.md)。

[预检](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-webhook-preflight.json) 覆盖 27 个相对依赖文件；外部依赖仅 `nsh`、`nsh/base`、`nsh/desktop`、`nsh/test`、`buffer`。[夹具配置](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/connector-webhook/nsh.json) 的 dependencies 为空，无 Rust root，不导入实际 Session、Remote、原生模块或真实 IO。生产 store 与页面通过脚本边界运行，不能把假 Host 回执称为真实联网。

这是新配置编辑、一次性 OAuth 和 Webhook 消费目标，区别于此前已停止的安装/导入、统一 check、Remote、画布与旧宽度方向。本阶段没有调用那些旧目标。

## 三次执行与限制

| 原始日志 | 实际执行 | 结论 |
| --- | --- | --- |
| [第一轮](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-webhook-1.log) | 12 项，10 通过 / 2 失败 | 十项源配置、canonical/ACK、无 Bot、一次性消费、身份与丢失保护、跨页锁和保存资格用例通过。页面两项在截图处因命令漏 `--target macos` 失败，`open({platform:'macos'})` 本身不启用真实绘制。 |
| [第二轮](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-webhook-ui-2.log) | 4 项，4 通过 | 两个真实 macOS 页面用例通过。`--filter 'actual '` 还匹配了两项已过的数据用例，发生不必要重复，不能描述成只跑两项。生成配置编辑、OAuth accepted、Webhook 读取截图；密钥轮换与关闭清除有结构化断言。 |
| [第三轮](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-webhook-unknown-3.log) | 2 新项，1 通过 / 1 失败 | Webhook Unknown 不显示旧 key、关闭重开仍封锁通过；Connector 扩展用例在错误 `app.scroll(selector,{y:700})` 参数处失败，未到配置值/Unknown 页面断言。官方第二参为数字；现仅静态改为 700，未重跑。 |

[测试源码](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/connector-webhook/Capabilities.test.tsx) 当前 14 个不同用例，十三项有通过证据，共 18 次执行、15 次通过、3 次失败。不是最终全量 14/14。本方向已用三次，禁止以过滤器、文件或入口变更做第四次。第二轮之后追加了跨操作禁用与保存后刷新异常处理，这两处当前修改尚未获得运行验收；测试滚动参数修正同样未运行。最终来源、日志、截图及 native/index 边界 hash 见 [证据清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-webhook-evidence.json)。

## 真实截图模型审查

模型实际查看四张 NSH/macOS 进程内原生绘制截图。日志明确 WindowServer 图像为空，因此不是系统实拍、正式产品或真实服务证据。

- [源编辑 light](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-source-editor.png)：1100×800 窗口。标题、说明、名称、源命令、保存/关闭可读，无观察到按钮重叠；args 下部位于滚动边界，不能称全部字段同时可见。下部滚动和展开 patch 未完成验收。
- [OAuth accepted light](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-oauth-accepted.png)：1100×800。一次性夹具码、显式打开及刷新按钮完整，明确“尚未确认登录完成”，背景公开投影仍为未登录；不把受理当完成。上述两图来自后续禁用/刷新处理修正前的源码。
- [Webhook dark](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/routine-webhook-dark.png)：800×650。URL、遮罩 key、显隐、轮换与关闭清晰，无观察到裁切或重叠。
- [Webhook Unknown dark](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/routine-webhook-unknown-dark.png)：800×650。未知提示与关闭可读，读取/轮换置灰，凭据字段消失。夹具底部 proof 是低对比诊断文本，不计为产品文案视觉验收。

## 真正未完成项及后续路径

当前新 native 源码的宏/声明/类型与 worker 行为、真实 Host 保存和回调、实际 OAuth/device-code 登录、真实 Webhook 读取及轮换、公开投递和最终 App 构建/打包均未验收。无生产 Host/凭据/账户/SSH/外网操作，Remote 不实例化、不配置、不启动。原编译/Remote/旧页面熔断不重置。清理沿用既有结果，本阶段额外删除源码/产物均为零。

已证事实是准确冻结材料、脚本边界的已列用例与四张真实原生绘制图；剩余假设是最终 native 和整套 TSX 可联合构建、合法隔离 Host 行为符合契约，以及未到达的 Connector UI 分支按静态代码执行。两条实质不同后路：继续仅做官方协议/生命周期源码审查，列出可证明的实现缺口；或由主会话协调已熔断目标的根因与合法验收条件，再安排当前 native、统一类型、隔离 Host 和剩余 UI 的真正验收。不能把换路径的 UI runner、直接编译器或改 filter 当作绕过。

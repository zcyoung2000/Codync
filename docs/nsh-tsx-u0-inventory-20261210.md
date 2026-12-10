# U0 官方到 NSH 可审计迁移清单

快照：官方 `official-electron/` commit `4e24cd9faf3fdf8fffb6799e88dbc61d128b535b` / desktop 2.56.0；NSH 0.8.0。集成基线：`codync/nsh-tsx` `62f6be1ece196763f3cfd7eb83ee6401dda898ec`。未跟踪 `docs/nsh-tsx-remote/` 不属于本清单输入，原样保留。

本清单与 [`nsh-migration-inventory.md`](nsh-migration-inventory.md) 配套：旧逐文件索引提供所有 768 个跟踪来源路径；下表以官方稳定功能 ID 为迁移验收行，给出组件入口、当前 TSX 落点、系统/API 能力、native contract、可核实证据、缺失部分与 owner。旧索引里的 checkbox 是历史状态，不再作为当前完成判断。

## 分母与完成率规则

- **追溯分母**：768 个官方文件索引条目，按原索引 13 类计算：renderer views 363、design system 24、stores 35、Host client 1、renderer logic/hooks/tests 116、assets 52、shared/protocol 96、renderer roots 3、main/channel 44、preload 2、native helpers 2、tools 20、desktop build config 10。逐路径清单在 `nsh-migration-inventory.md` 对应各节；文件数不能当成功能数量，也不按 LOC 计算进度。
- **产品完成率分母**：[`nsh-migration-plan.md`](nsh-migration-plan.md) 的 27 个官方功能 ID，每项权重相同 `1/27`（约 3.704 个百分点）。这样不按主观代码量、复杂度或页面截图给权重；复用 Host/Rust 不算迁移 UI，文件多不额外加权。
- **某 ID 记 1 分的严格条件**：官方范围逐项有映射；该 ID 必需的 TSX 行为完整且没有 placeholder；所有所需 native/NSH contract 已冻结且接线；该 ID 定向回归通过；需要 Host/OS/视觉/平台目标的验收都通过或有用户批准的等价差异。任何一个适用门槛未闭合，该 ID 当前记 0 分。代码已写/测试通过但未验 Host/OS 时作为“部分实现、有证据”记录，不提前计分。
- **100%**：27/27 完整 ID 闭合，且 768/768 来源条目都映射到功能 ID 或明确标为非产品代码/资产；所有适用真实目标门禁闭合，无“阻塞/未实现/仅源码覆盖”。发布签名以用户批准的目标平台矩阵为准，不用 ad-hoc 包代替正式发行签名。
- **当前严格完成率**：0/27（0%）；这只表示没有任何功能 ID 已闭合全部必要验收门槛，不表示没有产品代码或测试通过。部分实现与实际测试证据逐 ID 列在下表；未闭合项不隐藏在一个“完成百分比”里。
- **质量门禁独立展示**：全量测试通过率、check/build/package、Host、OS、真实可见 UI、签名/安装各自单列，不与 27-ID 产品分数混成一个数字。旧/当前 full-suite 计数分别留存，不把同一测试重复复验累计。
- **状态词**：`运行通过`=指定命令在记录基线上实际通过；`源码覆盖`=实现/测试源码存在但该目标未执行；`部分实现`=确认行为已有但完整范围未达到；`未实现`=当前没有功能接线；`外部阻塞`=精确需求与缺失条件记录，不猜替代 API；`完整验收`=达到上列所有适用门槛。未检查不是通过。

## 功能 ID 逐项交叉映射

`native/system` 列中 `无` 表示当前行为可用 TSX/NSH 公开 API；不表示真实 OS 目标已验收。测试路径表示现有可复核证据，非列出测试不等于完整测试覆盖。

| ID / 权重 | 官方入口与组件职责 | 当前 NSH TSX 落点 | NSH/native contract | 当前证据状态 | 未闭合 / owner |
| --- | --- | --- | --- | --- | --- |
| WIN-01 · 1/27 | `renderer/views/ChatWindow.tsx`, `WindowBar.tsx`, `StartupRecovery.tsx`; main windows/deep links/single instance | `App.tsx`, `src/app/MainWindow.tsx`, `src/app/desktop.ts`, `ActivityWindow.tsx` | `nsh/desktop` Window/Application; `nsh.json` windows/scheme | 全量 TSX 543/543、check/build/package 在 `62f6be1` 后通过；未启动 app | 安装启动/退出恢复/多屏和 deep-link 生命周期未验；TSX + release/OS owner |
| WIN-02 · 1/27 | `HostStateView.tsx`, main Host controller/service/proxy | `src/app/store.ts`, `MainWindow.tsx` | `codync-native` Session poll/command/read contracts | TSX fixture覆盖状态；未连接真实 Host | 隔离 loopback Host 与安装 Host 生命周期未完整验；Host/native + TSX |
| NAV-01 · 1/27 | `NavRail.tsx`, `ChatWindow.tsx`, `SearchPalette.tsx` | `MainWindow.tsx`, `features/search/SearchPalette.tsx` | NSH menu/keymap; existing reads/navigation contracts | SearchPalette commit `3c0b391` 是祖先；定向全量在 527077e及更新阶段通过 | 官方 desktop command event、多窗口/Host全路由未验；TSX/runtime |
| BOT-01 · 1/27 | `BotRoster.tsx`, `BotRow.tsx`, roster sections/filters | `MainWindow.tsx`, `store.ts`, `bot-visibility.ts`, `tray-work.ts` | projection/work-projection, bot visibility/updateBot, work-queue contracts | Search/Bot/Tray模型有定向用例；本轮补齐截断空 roster 的独立提示和刷新入口，Shell.test 9/9、check/build通过 | 官方拖放顺序依赖 Bot.position，当前只读投影未含该字段，不能安全伪造排序；真实 roster、Host/SSE 未端验；TSX + native projection/Host fixture |
| BOT-02 · 1/27 | `bots/BotEditorView.tsx`, `NewBotView.tsx`, `GroupEditorView.tsx`, `ImportBotsView.tsx`, templates/folder/model | `features/bots/*`, `BotEditor.tsx`, `FallbackEditor.tsx` | `feature-contract.md` `createBot/updateBot`; bot-capabilities projection, compaction symbolic contract | New/edit group now allows blank name by deriving member names in selected order; `GroupName.test.ts` 2/2, check/build pass. | 模板导入冲突、Group完整 CRUD、OS FolderPicker、全字段真 Host读回缺项；TSX/native OS |
| BOT-03 · 1/27 | `bots/MemoryView.tsx`, `MemoryFiles.tsx`, `MemoryInfoSheet.tsx` | `features/memory/MemoryPage.tsx`, controller/model/info | native memory reads in feature contract | Memory 页面/model/controller测试在 543 suite 内 | 全部来源/编辑权限/Host持久性/容量生命周期待验证；TSX + Host owner |
| CHAT-01 · 1/27 | `chat/ChatView.tsx`, `ChatLog.tsx`, `ChatRows.tsx`, `FindBar.tsx` | `features/chat/ChatPage.tsx`, `session.ts`, `FindBar.tsx`, `conversation.ts` | `chat-contract.md`, `feature-contract.md` mainHistory | 引用跳转会按需读旧页并带目标/边界保护（5/5）；发送用户消息会回到最新（1/1）；check/build通过 | 真实 SSE、完整 Host 分页、可见窗口滚动和可访问性未完整验；TSX + isolated Host |
| CHAT-02 · 1/27 | `chat/Composer*.tsx`, `Attachments.tsx`, `QueuedMessages.tsx`, 群聊@成员、drag/drop、verified image copy | `features/chat/ChatPage.tsx`、`mentions.ts`、`uploads.ts`、`app/uploads.ts`、`ComposerDictation`、`copy-image.ts` | uploadChunk、file picker、Clipboard、NSH `Input`/`keymap`、group `members` + Bot roster metadata | Existing `readAttachment`/`PreviewRequest`/`previewValid` remains the verification path; inline image preview/copy and group mention filtering/menu interaction are implemented. Slash suggestions consume projected Agent commands and installed enabled skills, including explicit group-member Skill aggregation. | 真实OS clipboard/paste/drop、附件与真实Host上传端到端、官方点阵/customIcon头像完整复刻、真实成员配置、物理IME/可见UI验收未闭合；TSX + native contract/OS/Host |
| CHAT-03 · 1/27 | Markdown/trace/tool/permission/decision/handoff components | ChatPage entry renderers, slash command candidate adapter and existing cards | chat entry schema + mutate receipts; projected `agentCommands`; global `skills` read; official notice `data.handoff/agentSwitch` fields | Agent command and enabled installed-skill slash candidates have focused tests; Handoff/AgentSwitch notices now display bounded known status and identity, with carried text behind explicit disclosure; no transfer mutation is implied. | 完整Markdown、trace、permission/decision及 draft handoff edit/keep/Continue 动作尚未完整移植；旧Host矩阵、真实事件/receipt仍未验；TSX + Host |
| CHAT-04 · 1/27 | `chat/ThreadChat.tsx`, `WorkRows.tsx`, `WorkCapsule.tsx`, timeline/PR/files | `ThreadList.tsx`, `ThreadTools.tsx`, chat session/work-actions/work-queue | threadHistory, work-queue contract | On an explicitly marked thread transcript entry (`kind=user`, `data.from=host`), NSH folds the first Host brief and renders later Host briefs as selectable quotes; `ThreadBrief.test.tsx` 1/1, check/build pass. Prior queue/navigation evidence remains. | 真实 transcript/events/PR-diff及旧线程保留/Host receipt未端验；TSX + Host |
| THREAD-01 · 1/27 | `ThreadsPage.tsx`, `ThreadStart.tsx`, thread detail/config | `features/chat/ThreadList.tsx`, `ThreadModelEditor.tsx`, thread history/navigation | thread-history + work projection/queue contracts | filter/group/order/navigation有测试或代码证据 | 完整配置/filter/search与真实跨Bot Host未验；TSX + Host |
| WORK-01 · 1/27 | `workflows/WorkflowsView.tsx`, canvas/nodes/edges/runs/pins | `features/workflows/*` | workflow revisions/run receipts via feature contract | 相关TSX suites current run passed | 伴随聊天/自动保存、实时 run状态、真实 Host runs与全部视觉手势未闭合；TSX + Host/UI |
| EXT-01 · 1/27 | `marketplace/MarketplaceView.tsx` and connectors/skills/catalog/login | `features/extensions/*` | agentAuth, connectorOAuth, skill/connector reads; curated projection | summaries/forms covered by some unit/UI tests and full suite | 真实catalog/OAuth/vault/多computer操作未测；TSX + isolated external service owner |
| ROUT-01 · 1/27 | `routines/RoutinesView.tsx`, editor, schedule/follow-up/webhook | `features/routines/RoutinesPage.tsx`, RoutineWebhookPanel | routines/runs reads, mutate, routineWebhook contract | current full suite passes; routine subset histories mixed | OS FolderPicker、真实 schedule/webhook/secret/Host状态未闭合；TSX + Host/OS |
| LIB-01 · 1/27 | `library/LibraryView.tsx`, ArtifactView, file download | `features/library/*` | readArtifact/renameArtifact/readFile/saveArtifact/saveBotFile/openArtifact contracts | 543 TSX + 20 fixture protocol tests pass; no picker run here | 真实Host文件、disposable VM picker/cancel/overwrite/default-app、viewer gesture缺口；OS VM + native owner |
| SETTINGS-01 · 1/27 | SettingsView account/general/appearance/notifications/dock | `features/settings/SettingsPage.tsx`, preferences | NSH Storage/Notifications/Application; Remote auth contract (disabled) | preference/Settings tests in full suite | account sign-in/delete、OS prefs/真实通知/存储重启目标未验；TSX + identity/security owner |
| SETTINGS-02 · 1/27 | Computers/Network/Access/pairing/SSH/Cloud | ComputersPage, NetworkPage, RemotePage | Remote contract exists, activation disabled; pairing/Host contracts | synthetic/fake Remote tests; no live login | Remote/Cloud/account/SSH真实性、权限/配对 E2E；Remote默认关闭，SSH unsupported；identity owner + isolated tenant |
| SETTINGS-03 · 1/27 | VoiceChatSettings, CallView, dictation engines | `features/voice/*`, ComposerDictation, ReadAloudButton | `nsh-extra` Speech, `codync-system` SpeechOutput | dictation suite 3项 included; current TSX full suite | 真实麦克风听写/输出与 permission prompt未验；实时call/provider/device选择缺等价NSH contract；OS VM/voice owner |
| SETTINGS-04 · 1/27 | UsageLimits/UsageChooser and tray usage | UsagePage/usage-model | usage reads + preferences; no direct service credential call | Usage model/page suites in prior full suite | 当前 usage rows/Host真实性与OS tray图视觉未验；TSX + isolated Host |
| SETTINGS-05 · 1/27 | UpdateSettings, UpdateButton, UpdateNeededCard; main updater | UpdatesPanel | `nsh/updater` check/download/install API | manual UI/source covered; no release feed configured | trusted feed/signing roots 缺失；不准自动网络检查/添加未知源；release owner |
| SCREEN-01 · 1/27 | ScreenViewer/ScreenNotice and main screen helper | Settings Access明确未接入 | no NSH 0.8 screen capture/WebRTC/input contract | 未实现 | 需Host/native screen stream、设备/权限/输入生命周期合同与专用硬件环境；native/OS owner |
| ISLAND-01 · 1/27 | IslandWindow/Views/Usage/approval and notch geometry | 无伪造替代 | NSH generic Window only; no notch/Island native API | 未实现 | 需macOS notch geometry/system panel APIs及可见设备验收；native/OS owner |
| TRAY-01 · 1/27 | main `tray.ts`, renderer `tray-summary.ts` | `src/app/desktop.ts`, `src/app/tray-work.ts` | `nsh/desktop` Tray/Menu + `work-queue-contract.md` | `TrayWork.test.ts` 2/2, full suite 543/543, check/build/package pass | 本阶段真实菜单窗口/多平台 tray未验；OS UI owner/QA |
| SYS-01 · 1/27 | main/preload bridge: files/auth/SSH/cloud/speech/notifications/update | app/desktop, voice, library, remote, Settings | per-capability contracts in `ext/codync-native/*-contract.md`, `codync-system` | 运行/合成测试覆盖各片段 | 整体平台权限、Keychain/真实OAuth/OS通知剪贴板未验；多个 native/OS owners |
| SYS-02 · 1/27 | shared assets/theme/l10n/accessibility/keyboard/VoiceOver | `src/ui/*`, theme, keymap usage | NSH accessibility roles/system theme APIs | 结构/键盘某些测试通过 | 全量读屏、动态文字、reduced motion、RTL/跨平台实际 review未完成；UI/QA |
| DATA-01 · 1/27 | shared models/store/cache/paging/old-host compatibility | `features/contracts.ts`, `app/store.ts`, history adapters | `contract.md`, chat/history/projection contracts | projection/history/session tests included in 543 | 旧Host矩阵、升级/恢复持久化和真实EventSource未全验；native + TSX + Host |
| DIST-01 · 1/27 | desktop build config, installer/update/uninstall/data retention | `nsh-client/nsh.json`, package workflow | NSH package/updater signatures | macOS arm64 ad-hoc package built and codesign integrity verified | 未安装启动；无跨平台build/upgrade/uninstall与Developer ID notarization；release owner/目标平台CI |

## 27 项三层状态速查

此表把“实现存在”“有结构测试”和“真实目标门槛”拆开；它不替代上面的逐项证据。`源码部分`表示有可定位 TSX/native 接线但未覆盖完整官方职责；`结构测试局部`表示有代码级/fixture 用例，不表示真实系统或 Host 行为；`真实门槛未闭合`均不计产品完成分。

| ID | 源码状态 | 结构测试状态 | 真机/Host/OS/视觉门槛 |
| --- | --- | --- | --- |
| WIN-01 | 源码部分 | 结构测试局部 | 安装启动、退出恢复、多屏/deep-link、WindowServer 视觉 |
| WIN-02 | 源码部分 | 结构测试局部 | 隔离真实 Host 的离线/连接/恢复生命周期 |
| NAV-01 | 源码部分 | 结构测试局部 | 桌面命令事件、多窗口路由与真实窗口可见验收 |
| BOT-01 | 源码部分 | 结构测试局部 | 真实 roster/SSE、拖放与多 Bot Host 验收 |
| BOT-02 | 源码部分 | 结构测试局部 | Group/import 冲突、FolderPicker、Host 完整读回 |
| BOT-03 | 源码部分 | 结构测试局部 | Memory 来源/容量及 Host 持久性 |
| CHAT-01 | 源码部分 | 结构测试局部 | 真实 SSE、历史分页/滚动及可访问性 |
| CHAT-02 | 源码部分 | 结构测试局部 | OS clipboard/paste/drop、真实 Host 上传与平台权限 |
| CHAT-03 | 源码部分 | 结构测试局部 | 旧 Host/entry schema 行为矩阵与真实 receipts |
| CHAT-04 | 源码部分 | 结构测试局部 | 真实 transcript/events、PR/diff 与 Host 队列回执 |
| THREAD-01 | 源码部分 | 结构测试局部 | 跨 Bot Host 配置/筛选/历史读回 |
| WORK-01 | 源码部分 | 结构测试局部 | Host run 生命周期、自动保存及真实画布视觉/手势 |
| EXT-01 | 源码部分 | 结构测试局部 | 隔离 catalog/OAuth/vault 与多 computer 操作 |
| ROUT-01 | 源码部分 | 结构测试局部 | FolderPicker、真实 schedule/webhook/secret/Host 状态 |
| LIB-01 | 源码部分 | 结构测试局部 | Disposable VM 中系统保存/取消/覆盖/default-app 与 Host 文件 |
| SETTINGS-01 | 源码部分 | 结构测试局部 | 系统通知/存储重启、账户与 OS 偏好验收 |
| SETTINGS-02 | 源码部分 | 结构测试局部 | 隔离账户/Cloud/配对/Remote；Remote 保持关闭，SSH unsupported |
| SETTINGS-03 | 源码部分 | 结构测试局部 | 麦克风/朗读权限与平台验收；实时 Call 无等价 API |
| SETTINGS-04 | 源码部分 | 结构测试局部 | 真实 Usage Host 数据与平台托盘视觉 |
| SETTINGS-05 | 源码部分 | 结构测试局部 | 当前没有可信 release feed/signing roots；不可猜测联网更新源 |
| SCREEN-01 | 未实现 | 无结构测试 | 需 screen stream/WebRTC/input contract、权限与硬件环境 |
| ISLAND-01 | 未实现 | 无结构测试 | 需 notch/Island 原生几何/API及真机验收 |
| TRAY-01 | 源码部分 | 结构测试局部 | 真实系统菜单窗口、多平台 tray 与视觉验收 |
| SYS-01 | 源码部分 | 结构测试局部 | Keychain、OAuth、通知、剪贴板、picker 等各平台权限验收 |
| SYS-02 | 源码部分 | 结构测试局部 | VoiceOver/读屏、动态字号、reduced motion、RTL及真实视觉 review |
| DATA-01 | 源码部分 | 结构测试局部 | 旧 Host 矩阵、升级/恢复持久化及真实 EventSource |
| DIST-01 | 源码部分 | 结构测试局部 | 安装启动、升级回滚卸载、跨平台与 Developer ID/notarization |

**汇总**：27/27 均有未闭合真实目标门槛，故严格产品完成率仍为 0/27；其中 25 项有部分源码与结构测试，2 项（SCREEN-01、ISLAND-01）当前未实现且无结构测试。后续逐项关闭门槛时更新此表与证据，不按页面数量/测试数量主观折算。

## 外部验收分层（不可被测试数替代）

| 验收类 | 当前实际证据 | 不包含 | 最小补齐条件 / owner |
| --- | --- | --- | --- |
| TSX 单元/交互测试 | `nsh-client/.nsh/validation-tsx/full-suite-u9-tray-12907f1/summary.json`: 543/543, 0 skipped | native OS bridge三个UI tests、Host live、真实 OS UI | 每阶段变更后重跑定向及全套；TSX owner |
| Native protocol tests | Library fixture Python 20/20（仅 fixture server/protocol/sandbox policy）；先前 owner native crate claims在各HANDOFF记录 | 系统 picker/default app、当前HEAD native crate全套重新证明 | 每次 native改动单列crate测试与CI；native owner |
| Real Host | 无本轮真实Host连接 | fixture/fake Session、Remote fixtures | 独立随机loopback Host、dummy token/HOME、禁止默认Host及生产凭据；Host owner |
| OS picker/default-app | 无；`--mode os`未运行 | read/corrupt fixture、protocol mock、receipt | disposable macOS VM、禁网络/无账号/无共享目录剪贴板/浏览器handoff、人工按README执行并核SHA；native/OS owner+operator |
| Visual/accessibility | headless UI assertions only; WindowServer screenshot evidence unavailable | layout assertion、fixture tree、空截图 | 能产真实WindowServer图的macOS runner/权限与同状态官方对照；UI/QA |
| Package/release | 42 MiB macOS arm64 ad-hoc `.app`; codesign integrity | installed launch/upgrade/uninstall、Developer ID/notarization | disposable install account/VM；跨平台CI；受信Developer ID和notary access；release owner |

## 快照审计规则

每轮在文件尾新增一个带 HEAD/upstream、命令、精确数值、日志路径和文件 SHA 的快照；不得重写旧计数或把相同用例重复执行累计。路径映射变更应说明是官方同名组件、行为等价替代还是明确未实现。Native contract 必须写具体 contract path；只引用 `feature-contract.md` 不够时列具体条款文件。Remote默认关闭、SSH unsupported；任何账户、Cloud、Keychain、生产Host、生产token都不在此审计授权内。

## 2026-12-10 增量阶段：CHAT-02 图片附件内联预览

- 基线：`codync/nsh-tsx` HEAD/upstream `f756a528ba1839208b19672cc6a756a7afafd5f7`；既有未跟踪 `docs/nsh-tsx-remote/` 保留原样。
- 官方对照：`official-electron/apps/desktop/src/renderer/views/chat/Attachments.tsx::AttachmentList` 对图像名渲染内联 `AttachmentImage`，点击进入 `AttachmentViewer`；其他附件显示文件卡片。
- NSH实现：`nsh-client/src/features/chat/ChatPage.tsx` 沿用 `Conversation.readAttachment`、`PreviewRequest`、`previewValid` 的当前 entry/file/target fence；仅匹配身份且已校验为 `kind: image` 的数据以内联图片展示。关闭展开会取消预览请求；文本附件保留对话框预览；图片复制沿用既有 Clipboard 路径。未改 API/native/Host wire。
- 定向验证：`cd nsh-client && nsh test tests/chat/ChatPage.test.tsx`：12 passed / 1 failed / 0 skipped。新增 `verified image attachments expand inline and collapse without rendering unchecked data` 通过；唯一失败为既有 `real message menu creates a new thread with the exact loaded quote` 里的 `app.screenshot`，runner 明确报 `a screenshot needs a real platform, which draws the app: run the test with --target`。未更换参数重跑/规避该平台门槛。
- 类型/构建：`cd nsh-client && nsh check App.tsx` 通过；`cd nsh-client && nsh build App.tsx` 通过（bundle 936.2 KB JS、3.7 MB bytecode）。保留 build warning：`codync-artifact-view` 的 `ArtifactContainer` 与 `.available` 缺 doc comment。
- 当前源码 SHA-256：`ChatPage.tsx` `132fc2171f01ad20f1b116f691bafc1a47758add78d30923e74295787156fb42`；`ChatFixture.tsx` `362ca068fb5f8643f47dc1114a96f32e854ab126ac94c20694491e55aa56cb7b`；`ChatPage.test.tsx` `7a208b56e574ec09812be0d253cd4769f48f794e494324b94b4c68d2f960e08f`。
- 剩余门槛：fixture 使用合成图片与 Conversation fake port，不证明真实 Host 下载、系统剪贴板权限或窗口视觉。slash command 现有结构测试不证明真实 Host/ACP更新或真实窗口键盘/视觉。

## 2026-12-10 增量阶段：CHAT-04 Host 线程说明呈现

- 官方行为：`official-electron/apps/desktop/src/shared/threads.ts::isTold` 以 `kind === 'user' && data.from === 'host'` 标识 Host 指令；`shared/work.ts::threadEntries` 折叠首条说明；`renderer/views/chat/ThreadChat.tsx::Told` 提供展开/收起，后续 Host 指令以 quote 样式呈现。
- NSH实现：`nsh-client/src/features/chat/ChatPage.tsx` 仅在当前 thread target、entry `botId` 与 `threadId` 一致时查找首条 Host brief；首条折叠呈现，后续同标记消息以可选择引用文本呈现。只消费现有 entry `kind`/`data.from`/`data.text`，不新增 read 或推断命令。
- 定向验证：`cd nsh-client && nsh test tests/chat/ThreadBrief.test.tsx`：1/1 通过，覆盖首条初始说明展开/收起、后续 Host 指令保留呈现。fake thread fixture，不代表 Host transcript真实性。
- 类型/构建：`cd nsh-client && nsh check App.tsx` 通过；`cd nsh-client && nsh build App.tsx` 通过（938.2 KB JS、3.7 MB bytecode）；仅保留已有 `codync-artifact-view` 缺 doc comment 警告。未运行 screenshots/Host/完整 runner。
- 合同边界：使用已冻结 `nsh-client/ext/codync-native/feature-contract.md` `threadHistory` 页面返回和 entry schema，不改 native；在线 Host 与线程真实 transcript仍未验收。

## 2026-12-10 增量阶段：BOT-02 群聊默认名称

- 官方对照：`official-electron/apps/desktop/src/renderer/views/bots/NewBotView.tsx::NewGroupView` 按成员选择顺序拼接名称作 placeholder，并在提交时使用 `name.trim() || defaultName`；`GroupEditorView.tsx` 对编辑同样使用成员名称 fallback。
- NSH实现：`nsh-client/src/features/bots/group-name.ts` 按显式 member IDs 和当前 roster 显示名称形成默认名；`BotEditor.tsx` 创建/编辑群聊时显式名称优先，否则提交该默认名；找不到可用名时仍拒绝空名称。只复用既有 `createBot/updateBot` 的 `name/kind/members` 字段。
- 定向验证：`cd nsh-client && nsh test tests/bot-group/GroupName.test.ts`：2/2，通过选择顺序、未知成员、重复 roster identity 和空名边界。
- 类型/构建：`cd nsh-client && nsh check App.tsx`、`cd nsh-client && nsh build App.tsx` 通过；保留已有 artifact-view 缺 doc comment 警告。未运行 Host/截图/完整 runner。
- 剩余门槛：测试覆盖默认名投影逻辑，不是 BotEditor UI 或真实 Host mutation；群聊其余 CRUD/import 与 Host 回执仍未闭合。

## 2026-12-10 增量阶段：BOT-01 截断 roster 空状态

- **基线**：`codync/nsh-tsx` HEAD/upstream `b0fbeb3c15bedde2bb7b3eced46c1171a7e62966`；未跟踪 `docs/nsh-tsx-remote/` 保持原样。
- **官方/契约审查**：官方桌面 `Bot.position` 是同 pin band 内拖放排序值（`official-electron/apps/desktop/src/shared/models.ts`），`renderer/lib/computer-roster.ts::rosterOrder` 按 pin band、position、lastAt 排序。当前 NSH poll Bot 投影没有可信 `position`，且 native `updateBot` 白名单不接受排序写入；本轮不猜顺序、不改 native。
- **实现**：`MainWindow` 在 roster 投影缺失、bots/budget 截断或 owner row 截断时，若筛选后无行，显示“Bot 列表尚不完整”及显式重新读取入口；仅完整在线 roster 才显示“没有匹配的 Bot”，离线继续显示未连接状态。复用 `rosterIncomplete` 与既有 `store.refresh()`，不改变 Bot 选择/写操作资格。
- **定向验证**：`cd nsh-client && nsh test tests/shell/Shell.test.tsx`：9/9 通过；测试使用隔离 FixtureSession，不连接 Host。首次执行的断言错误仅因精确字符串比较过短，实际屏幕文本已显示完整说明；修正断言后整文件通过。
- **类型/构建**：`cd nsh-client && nsh check App.tsx` 通过；`cd nsh-client && nsh build App.tsx` 通过（939.4 KB JS、3.7 MB bytecode）。仅保留既有 `codync-artifact-view` 缺 doc comment warning。没有运行冻结的 full runner、Host、截图、OS 或 package。
- **源码 SHA-256**：`MainWindow.tsx` `02ecc753249b2bf373f4195869532250c11753405dc6fd309e0cdac766e746e5`；`FixtureSession.ts` `be2da5db6d1f634e00ca0c7abc3574eac1c2e8ccd6867c36e668361f98848693`；`ShellFixture.tsx` `8607cdae6cea95b0b5d6e1a56fd083514c610050ceaf87c83963421c55834b49`；`Shell.test.tsx` `9a32807c2ca72df0af52d7bb8bfae6f2cd08acb98f49e2ae1b0ee05e535f3947`。
- **状态/下一项**：BOT-01 仍部分实现，不计完整 ID 分；真实 roster/SSE 与拖放排序需包含精确 `position` 只读投影及受支持排序写入的 native contract。Agent commands 是独立只读投影，不替代 position/排序合同。

## 2026-12-10 增量阶段：CHAT-01 引用跳转读取更早历史

- **基线**：`codync/nsh-tsx` HEAD/upstream `de3f69e5d09444778e150d806966b91ea3e38bf3`；未跟踪 `docs/nsh-tsx-remote/` 未触碰。
- **官方/契约对照**：官方 `ChatRows.tsx::QuoteRow` 点击已载入引用后滚动到原消息；NSH 原实现遇未载入引用仅提示手动加载。当前已有 `Conversation.loadOlder` 及 frozen `feature-contract.md` mainHistory page/cursor/window/journal 约束，无需新 native seam。
- **实现**：显式点击引用后，在当前 target/session仍有效时最多顺序加载20页；找到 exact entry ID 后滚动居中。目标切换/组件卸载立即停止继续发页；读取失败、无更早页、无进展及达到上限时停止并明确提示；不自动重试，不改变游标或成功页替换规则。
- **定向验证**：`cd nsh-client && nsh test tests/chat/QuoteJump.test.tsx`：1/1 通过；隔离 ChatFixture 合成一条未加载历史消息，不连接真实 Host。
- **类型/构建**：`cd nsh-client && nsh check App.tsx`、`cd nsh-client && nsh build App.tsx` 通过（940.7 KB JS、3.7 MB bytecode）；保留既有 artifact-view 缺 doc comment warning。完整冻结 runner、Host/SSE、截图、OS/package 未运行。
- **源码 SHA-256**：`ChatPage.tsx` `211a214c2ce672e26325fc004aaa5cb2a16ef3078747b3929d56fcd8ebb076f3`；`ChatFixture.tsx` `a00b7613f681d35e697849be196a63cbc432310d30f514fa8ed8aaa9d360c657`；`QuoteJump.test.tsx` `a9632487f079fb1d038d4d68cebe4eb174851efdee73cbc97c4a2bbb90f4984b`。
- **状态**：仅完成 CHAT-01 的本地历史交互子项，27-ID严格率不变；真实 Host history/event stream与大量历史下窗口体验仍待隔离 Host/UI验收。

## 2026-12-10 增量阶段：CHAT-01 引用分页保护与发送后回到底部

- **基线**：`codync/nsh-tsx` HEAD/upstream `7448da439f1c0afa0092e9b36ad1c8d4cacc36b9`；Remote 未跟踪材料原样保留。
- **官方对照**：官方 `renderer/views/chat/ChatLog.tsx` 在新用户消息成为末项时恢复 following 状态；滚动离开末尾时不因其它内容增长强制跳转。引用消息路径则在官方 `ChatRows.tsx::QuoteRow`/`ChatLog` 允许按需读取至目标。
- **实现**：NSH `ChatPage` 检测末条消息由非用户变为新用户消息时清掉“回到最新”提示并调用 `ListRef.scrollToEnd`；普通 Agent 更新不强制跟随。现有 QuoteJump 增加无历史页、读取无进展、20页上限、目标切换时不继续分页等保护用例，不改变既有冻结 cursor/window 合并实现。
- **验证**：`nsh test tests/chat/AutoFollow.test.tsx` 1/1；`nsh test tests/chat/QuoteJump.test.tsx` 5/5；`nsh check App.tsx`、`nsh build App.tsx` 通过（941.1 KB JS、3.7 MB bytecode）。均使用合成 ChatFixture，不代表真实 SSE/Host 或 WindowServer 可见滚动；full runner、package 未运行。并行启动两次 runner时曾出现 harness checksum error；按串行执行后所有对应用例通过。
- **源码 SHA-256**：`ChatPage.tsx` `63eff8eaafb339f101027e23eeb6d86851b126f338bb62a64ebcfc41d0ba92e9`；`ChatFixture.tsx` `5b1bba8e63df09f04096a403efb16465328a30dfccad606a401850eb8109d476`；`QuoteJump.test.tsx` `f0cfdc9efa1ca576b9527b3ca235221b0a6b70eee5ed20fba38aa17ede603278`；`AutoFollow.test.tsx` `dd4b4ede899640ff2232bcdf9755e53b01f02179ee73ccc2d8fc7e68ac6369f1`。
- **状态**：CHAT-01 仍未达到 27-ID完整验收；真实 Host历史/SSE、WindowServer滚动体验和无障碍核验继续保留为未闭合门槛。完整率仍为 0/27。

## 2026-12-10 增量阶段：CHAT-03 Agent slash command 候选

- **基线/集成**：TSX 集成树基于 `20a54049fc5321b9b635dc2d31754b2243440bcb`，经精确 native commit `b9824c1c6210338648336aab3ede9cac14640822`（parent `7448da439f1c0afa0092e9b36ad1c8d4cacc36b9`，为当前基线祖先）按提交审查集成；不是整分支合并。Native仅三路径白名单投影 `name/description/hint` 并链接其合同。
- **官方/数据合同**：官方 2.56.0 `Bot.agentCommands` / `AgentCommand` 与 `normalizeBot`；来源是 Host 对当前 Agent 的可用命令投影。TSX仅消费 `poll` Bot config `agentCommands`，不读取 raw event；native合同为 `nsh-client/ext/codync-native/agent-commands-projection-contract.md`，缺失字段兼容空列表、群聊空列表、非法数组整体拒绝，未知键丢弃。
- **实现**：Composer 在当前目标仍为在线、选中 Bot 与 target 一致且 caret 位于末尾时显示按 `/query` 过滤的 Agent 命令；与官方一致，线程可使用其所属 Bot 的命令，群聊不借成员命令。上下键移动、Tab/首个 Return 选中并补空格，完整命令再次 Return 才提交；Escape dismiss；点击选择复核 target/config，陈旧或非法数据不消费。仅写入当前草稿，不改 Host API/native wire。
- **验证**：`nsh test tests/chat/slash-commands.test.ts --target macos` 4/4；`nsh test tests/chat/AgentCommands.test.tsx --target macos` 4/4（包含群聊拒绝与所属线程可用）；`nsh check App.tsx` 与 `nsh build App.tsx --out .nsh/out/agent-commands-test` 通过。UI测试运行于 NSH macOS development host 的隔离 fixture，不连接真实 Host，也不是真实 ACP命令发现/窗口视觉验收。构建警告仍为 artifact-view 导出缺 rustdoc 注释；平台另提示 `Tokens` 未支持并忽略。
- **完成边界**：只完成可投影 Agent command 的 TSX 消费子项；native 投影新增3个边界单测后，`cargo test --offline -p codync-nshm projection::work_projection_tests` 为6 passed / 305 filtered，`cargo check --offline -p codync-nshm` 通过（4 crates compiled）。U0 27-ID严格完成率维持 `0/27`；真实 Host/ACP动态更新、真实可见窗口与键盘/无障碍验收仍未闭合。

## 2026-12-10 增量阶段：CHAT-03 本地已安装 Skill slash 命令

- **官方/契约对照**：官方 `renderer/views/chat/slash-commands.ts` 将 Bot 显式启用的 Skill 映射为 `/<skill-id> `；NSH frozen `feature-contract.md` 允许 global `skills {}` 读取已安装的公开 `id/name/description/source` 元数据，未使用 marketSkills 网络目录或 `skillDetails` 文件内容。
- **实现**：聊天目标组件用 `createRead` 读取本地 Skills 元数据；slash 候选只取 `config.skills` 显式启用且与安装清单 ID 匹配的条目，按 ID/显示名过滤，选择时插入合同要求的精确 Skill ID。缺字段/坏列表整体无候选；group成员Skill不从缺失的成员配置推断。
- **验证**：`nsh test tests/chat/slash-commands.test.ts --target macos` 5/5；`nsh test tests/chat/AgentCommands.test.tsx --target macos` 5/5；`nsh test tests/chat/mentions.test.ts --target macos` 3/3；`nsh check App.tsx`、`nsh build App.tsx --out .nsh/out/chat-skills-slash` 通过，产物 JS 947.6 KB、bytecode 3.7 MB。隔离 fixture read 不访问真实 Host；无真实 UI/视觉/IME验收。
- **状态**：只补齐单 Bot已安装 Skill候选子项，不启用安装流程、不调用网络目录；群聊组合成员Skills和官方 built-in `/fast`、`/side`仍未接线。CHAT-02未闭合OS/Host/视觉门槛，27-ID严格完成率仍 `0/27`。

## 2026-12-10 增量阶段：CHAT-03 Handoff 与 AgentSwitch 只读呈现

- **官方/数据字段**：以官方 `shared/models.ts::HandoffCard/AgentSwitch` 和 `renderer/views/chat/HandoffNotice.tsx` 为准；只读 `notice.data.handoff` 的 `status/text`，以及 `notice.data.agentSwitch` 的 from/to/back/resumed/manual/state/name/carried。未知状态/缺失必需身份按普通 notice fallback，不拼接猜测内容。
- **实现边界**：notice 显示已知状态及 Agent 身份名；携带文本需用户明确展开，支持收起。不添加原版 draft handoff 的 Keep/Edit、Agent执行或转交动作；status显示只代表 Host 当前投影，不表示命令成功或新 Agent 已完成。
- **验证**：`tests/chat/handoff.test.ts` 2/2（状态白名单、字段缺失、identity/carried）；`tests/chat/HandoffNotice.test.tsx` 1/1（明确展开、无 send dispatch）；此前 `ThreadBrief.test.tsx` 1/1。`nsh check App.tsx`、`nsh build App.tsx --out .nsh/out/chat-handoff-notices`通过（951.4 KB JS、3.7 MB bytecode）。隔离 fixture不代表真实Host事件或可见窗口验收。
- **剩余**：需要更宽 Host/mutation合同才能补编辑/keep/continue 等动作，本阶段不猜 API；CHAT-03与27-ID完成率不变，真实 Host/视觉/可访问性仍未闭合。

## 2026-12-10 增量阶段：CHAT-02 群聊 Skill slash 候选

- **基线**：`codync/nsh-tsx` HEAD/upstream `7701b15361becafd79a1f5c926e7fa72783c406a`；工作树仅有预存未跟踪 `docs/nsh-tsx-remote/`，原样保留。
- **官方对照**：`official-electron/apps/desktop/src/renderer/views/chat/slash-commands.ts` 明确群聊候选聚合其成员 Bot 显式启用的 Skills；AgentCommands 不属于群聊。Skill 只在命中全局已安装清单时展示，选择插入 Skill ID 文本，不表示已执行。
- **实现**：Conversation 的只读 Bot roster metadata 带出各 Bot `config.skills`（无效/缺省不造列表）；当前 group config 必须提供无重复的显式 member IDs，且每个成员在 roster 中唯一匹配并有有效 skills 数组，否则整体不显示群聊 Skill 候选。只复用既有 poll Bot config 与 `skills {}` 读取，不改 native/Host/API；单 Bot Agent command 与 Skill行为保持独立。
- **验证**：`nsh test tests/chat/slash-commands.test.ts --target macos` 6/6；`nsh test tests/chat/AgentCommands.test.tsx --target macos` 5/5（验证群聊不会借 Agent command，并能插入显式成员启用且已安装的 Skill ID）；`nsh check App.tsx` 与 `nsh build App.tsx --out .nsh/out/group-skill-slash-20261210` 通过，JS 952.2 KB、bytecode 3.7 MB。构建保留 `codync-artifact-view` 已知 doc-comment warning；UI 使用隔离 fixture，不代表真实 Host/SSE、IME、可见窗口或视觉验收。
- **状态**：只闭合官方群聊 slash Skill 候选子项；不改变 27-ID 严格完成率。CHAT-03 Handoff 编辑/Keep/Continue 仍需核对原生 action 白名单及安全回执合同；Remote默认关闭、SSH unsupported，未跟踪 Remote材料保持不动。

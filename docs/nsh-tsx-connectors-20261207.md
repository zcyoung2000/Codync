# Connector 配置与导入增量，2026-12-07

本轮在现有 Extensions 页实际补齐了自定义 Connector 环境变量、HTTPS 请求头、MCP 配置导入预检，以及安装回执和 Unknown 保护。真实执行的是当前产品 TSX 页面 / production store 在 QuickJS、macOS 原生渲染器中的独立夹具；native Session 边界为脚本实现，**没有真实 Host 安装、OAuth、凭据访问或新 Rust 编译证据**。完整客户端仍未达到可用交付标准。

工作树 [codync/nsh-tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50)，分支 `codync/nsh-tsx`；没有 commit、push、merge、正常 index 修改或新增清理。没有修改桥独占目录。上轮已完成的模型/选项控件与准确冻结前置继续保留，本轮没有重套补丁或重跑其测试；Remote 入口仍禁用，没有实例化、配置或启动。

## 实际接线

- [ExtensionsPage.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/ExtensionsPage.tsx) 接入独立配置编辑器，保留原目录安装、Skill 与 Login 入口，并增加安装状态与显式列表刷新。安装中或 Unknown 时阻止本页其他扩展写操作；Unknown 下仍可重新打开表单查看保护提示。
- [ConnectorEditor.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/ConnectorEditor.tsx) 按 NSH signal / computed / effect 构造命令和 URL 两种输入，不用 React 或 Web DOM。两种模式有各自的目标与键值草稿，发送时不会把环境变量带入 URL 模式或把请求头带入命令模式。配置值需要用户明确展开后明文编辑，隐藏时从渲染树移除对应输入；关闭和确认保存后清空当前表单，不写 Storage。
- [connectors.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/extensions/connectors.ts) 按首个 `=` / `:` 分隔键值，保留值中的后续分隔符和空值；拒绝畸形行、重复名称、请求头大小写重复、NUL、超量键值及 UTF-8 长度越界。名称 / 键名 200 字节、命令 / 单值 4096 字节、映射 100 项与 native 契约一致；另设 60 KiB JSON body 预检预算，为 native 完整命令 64 KiB 留出元数据空间。
- 导入支持官方 `mcpServers`、`servers`、`context_servers`、无包装映射和单项。逐项预检命令 / URL、args 和字符串映射；只显示名称、类型与键值数量。传递原始 JSON，不在 TSX 展开为多个安装请求，不进行文件或 HTTP 旁路。JSON 原文最多 32000 UTF-8 字节，导入最多 100 项；`args:null` 可保留。畸形 / 歧义配置与超预算输入本地拒绝，不代表 Host 已执行完整语义校验。
- 保存经现有 `FeatureClient.mutate` → production store → `Session.command('api', …)` 白名单源码，继续 global scope，无需选中 Bot。只有原方法、非空请求 ID、canonical 证据和完整且对应的公开 Connector 身份齐备时，页面显示 Host 已确认保存；accepted、部分导入或无证据的 HTTP 成功不会显示保存成功。保存不代表连通、Agent 可用或登录完成。
- pending / Unknown 元数据保存在按 FeatureClient 隔离的 WeakMap 中，不保存输入值；页面卸载、关闭、刷新不会清锁或重发。晚回执更新原共享状态，原页面不会误操作新挂载表单。native Unknown 的持久记录与不 ACK 仍由现有 store / 桥负责，本轮没有实现跨进程 Unknown 恢复。如果 canonical 回执在 TSX 层被判不完整，本地保持 Unknown；不能宣称 native 先前已经 ACK 的 canonical 记录也被转成了 durable Unknown。

## 静态依据与准确边界

本轮只核对必要契约，没有重复旧五阶段审计。准确模型前置的既有 tree / 逐文件核验记录见 [模型整合记录](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/docs/nsh-tsx-thread-model-20261207.md)。本轮前后 68 个 owned native 文件与正常 index 哈希保持一致。

依据是已冻结 [feature-contract.md](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/ext/codync-native/feature-contract.md)、[native schema](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nshm/src/bridge/features/schema.rs)、只读官方 [ConnectorSheets.tsx](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/marketplace/ConnectorSheets.tsx)、[导入实现](/Users/Henry/code/Codync/official-electron/host/src/market/install.rs)、[自定义 Connector](/Users/Henry/code/Codync/official-electron/host/src/market/custom.rs) 与 [命令解析](/Users/Henry/code/Codync/official-electron/host/src/market/command_line.rs)。NSH 使用固定 v0.8.0 的 [响应式文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/reactivity.md)、[输入文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/forms-and-keyboard.md) 和 [测试文档](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/website/docs/testing-and-trace.md)。没有修改任何官方来源。

custom native 白名单目前只接受 HTTPS，虽然官方导入实现允许 loopback HTTP；页面分别遵守这两条真实路径，没有用 import 绕过自定义表单限制。官方 URL 禁止 userinfo / fragment，本地也拒绝。命令的引号和实际服务认证仍留给 Host，不假称已本地验证。

## 已运行与失败记录

独立 [fixture manifest](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/connectors/nsh.json) 的 dependencies 为空，无 rust 项；当前 import 闭包只含 NSH 和内置 buffer，未导入 codync-native、Remote、HTTP、Keychain 或账号实现。所有调用使用既有隔离 HOME 包装器，有限测试进程均已退出并收取结果。没有以新入口重跑全局检查或旧集成测试。

| 本轮调用 | 结果 | 解释 |
| --- | --- | --- |
| [connector-config-1.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-config-1.log) | 12 项中 8 过、4 失败 | 数据 / 生产 store 协议通过。3 个表单实际上收到确认结果，但脚本 poll 复用可变引用导致诊断不刷新；第 4 个还揭示 disabled 读取未订阅 ledger 更新。原日志保留，没有把失败算成通过。 |
| [connector-config-ui-2.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-config-ui-2.log) | 仅受影响页面 4/4 | fixture poll 改为不可变快照；产品 disabled 明确读取 tracked attempt。首轮视觉发现多行 masked 输入仍显示假数据，因此改用明确展开 / 隐藏树节点。验证精确 command / env / headers、原始导入、保存身份、Unknown 重挂载 / 刷新、无第二次安装或 ACK。 |
| [connector-envelope-3.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-envelope-3.log) | 新隔离边界 1/1 | 原文 <=32000 字节、各值 <=4096 字节，只有再次 JSON 转义后的 body 超 60 KiB；断言明确命中该分支。首轮混合负例会先撞到字段大小，不能替代本条证据。 |

共 13 个不同功能用例有通过记录，三次共执行 17 个用例；**不是一次最终 13/13 绿测**。首轮八项早于 fixture 快照修正，未重新运行。没有第四次或直接 TypeScript / Rust 编译代跑。`git diff --check` 退出 0，不能代表类型或运行验收。静态 import 审计初次使用未锚定正则，把字符串中的 `import` 当声明；改为行首真实声明后才完成闭包核对。一次补丁调用包装格式被工具拒绝，没有修改源码，随后正确格式应用成功。

[结构化证据](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-evidence.json) 记录当前源码闭包、原始日志、截图与哈希，以及 native / index 未改边界；[记录脚本](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/record-connectors.mjs) 不运行任何测试或编译。

## 实际视觉审查

模型已逐张查看当前 [命令 light](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-command-light.png)、[URL dark/narrow](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-url-dark-narrow.png)、[导入预览](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-import-light.png) 和 [Unknown dark/narrow](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/connector-unknown-dark-narrow.png)。预览、隐藏状态、红色封锁提示、取消和禁用安装可读，未观察到相互遮挡。命令 / URL 图停在滚动后的预览位置，上缘姓名框有滚动裁切，不能宣称全部字段同时可见。首轮修正前图保留 `-before-state-privacy-fix` 后缀，都是夹具假值。

截图来自 NSH/macOS 实际进程内原生绘制；日志明确 WindowServer 图为空，因此不算 WindowServer 抓图、系统截图方向、正式 App 同状态或其他平台验收。没有浏览器或 HTML 模拟页面。

## 剩余阻断与后续条件

事实：现有白名单足以接通本轮两个安装动作；完整统一 check 第三次停于 TSX 类型错误，修正仍未获运行复验；Remote 第三次 WouldBlock / 析构 panic 后没有绿色复验。这些历史、本轮 Connector 三次调用和线程列表 / 模型停止方向全部承接，没有重置。

剩余假设是完整最新 TSX 通过类型检查、冻结 native 可构建和实际 Host 行为符合源码。真实验收需要合规处理已熔断编译方向，以及合法隔离 Host；本轮 mock 不冒称真实安装。Connector OAuth / 安装后源配置编辑还缺桥白名单中的 `connectorSignIn` / `connectorSignInFinish` / `updateConnector` 等精确契约。Routine webhook 虽有旧 runtime 模块，但当前冻结 FeatureClient read/action 与 Session 导出未接纳 `routineWebhook`，不能让 TSX 直接访问 token 或任意端点。没有为补齐表面控件发明这些能力。

至少两条实质不同的后续方向：由桥所有者提供上述凭据隔离、身份和 Unknown 生命周期的冻结契约后继续 TSX 功能接线；或先协调既有编译 / Remote 的根因及合法验收条件，再进行真正集成构建与隔离 Host 验收。本轮不自行解除停止条件。全量覆盖与缺口以 [总矩阵](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/docs/nsh-tsx-status.md) 为准。

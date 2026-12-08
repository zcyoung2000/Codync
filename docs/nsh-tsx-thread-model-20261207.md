# 选中线程模型与选项整合，2026-12-07

已在现有线程操作菜单增加真实 TSX 模型/选项编辑控件，并接入 store → `Session.command('api', …)` → 冻结桥白名单源码。完整冻结前置已准确审入；Remote 产品入口仍不可用，没有构造、配置或启动 RemoteSession。**这是源码整合及独立 QuickJS/macOS 夹具验收，不是新 native 二进制或真实 Host 可用验收。**

工作树是 [codync/nsh-tsx 工作树](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50)，分支 `codync/nsh-tsx`。没有 commit、push、merge 或正常 index 修改；没有进一步删除 Rust 文件。桥的修改所有权不变，只审入冻结补丁，没有复制其活跃树或手工改写其 native 实现。

## 冻结依赖与实际审入

从当前已接纳聊天 tree `862df7afdd48cdc0c855178ad283340e532e835b` 开始，只重建本轮必要的四个后续阶段，没有重做先前 skeleton/Session/chat 五阶段审计。四份 patch SHA、每路径 before/after SHA、完整结果 tree、八份官方输入 SHA 均独立匹配。先在临时 `GIT_INDEX_FILE` 顺序重建，再对产品每阶段核前置、`git apply --check`、精确应用及逐文件回读。

| 阶段 | Patch SHA-256 | 基线 → 结果 tree |
| --- | --- | --- |
| Remote 冻结候选 | `64e5fccfb76e837b98cecd24707e3a39c75bda962662ce18bde57865e96c4249` | `862df7afdd48cdc0c855178ad283340e532e835b` → `6ff61874ebb19ca937cba4c2e6bf64c97c18b17d` |
| Remote 显式初始化 | `dbe9a7caa2234eeb0963ca25618836c9f82e5a448006567be4d3918f98dd2859` | `6ff61874ebb19ca937cba4c2e6bf64c97c18b17d` → `0f4e90f128685b11f3cd37175c16fd4aa9b4d7c9` |
| 配置负例隔离修正 | `798de3796a2606acd61d8703bdcbe1789d0ce30be48e7fa2e3c840920c15e9cb` | `0f4e90f128685b11f3cd37175c16fd4aa9b4d7c9` → `51f9000396a973d2604536bc739ffc7dfdcc9935` |
| 选中线程模型/选项 | `f9db7d17e8425dcd26bb838035627a330005913ec0e62ec1124ee13aed2107e4` | `51f9000396a973d2604536bc739ffc7dfdcc9935` → `43f00b383437c4029ba2acbbcea5597b685a5bf5` |

共审入 23 个不同 native 路径；原 53 个输入全部先匹配聊天基线，最终 68 个 native 路径全部匹配结果 tree。根 Cargo/应用配置没有被历史骨架覆盖。Remote 前置包含独立注册类，但其最终 constructor 仅建立默认内存状态，只有显式 `startRemote` 才激活 worker。当前产品仅构造原 Chat Session，未导入 RemoteSession；不可用 adapter 及 Remote 导航门控保持原样。未嵌入账户配置、未安装回调 listener、未启动账户恢复。

[独立整合记录（逐文件）](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/selected-thread-model-integration.json)；[审入脚本](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/integrate-thread-model.mjs)。脚本首轮只读审计曾因错误地要求源码出现 `backend: None` 字面量而停止；实读源码确认其使用 `Lifecycle::default()`，修正审计断言后第二次完成。首次没有应用产品补丁。该静态工具失误没有重置任何编译或 Remote 预算。

## 产品控件与调用契约

- 复用 [ThreadTools.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/chat/ThreadTools.tsx) 的现有工作操作菜单；只增加“线程模型与选项…”，没有另造线程页或改已冻结的列表标题布局。未选中、未加载、只归档、缺 model、缺 talk 或 foreign source 的任务不能打开编辑。
- 新 [ThreadModelEditor.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/chat/ThreadModelEditor.tsx) 使用现有 NSH Dialog/Select/Input/Scroll 控件。支持 Agent 默认模型、Host 提供的命名模型、自定义模型 ID、该模型自己的目录选项，以及完整字符串选项映射；更换模型清空旧选项，未列出的当前值可保留。不会用 Bot 的 backend 覆盖线程实际 runsOn/agent，也没有 Agent/login 切换控件。
- [thread-model.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/features/chat/thread-model.ts) 严格保持显式 `id:null|string` 与必填 string-map options；匹配 native 的每项 200 UTF-8 字节、最多 100 项及控制字符约束。目标捕获 Session/selection/history 身份，复核实际 owner/task/thread、`talk:true`、source、模型与 Agent/login；发送前重新 tick/核对。已变化的模型草稿不会悄悄覆盖新投影。官方没有 CAS，本实现也不声称消除最后检查之后的外部写入竞争。
- `hello` 和 `agentModels` 通过现有 global read，不注入 selectedBot；模型目录只读查询不设置 refresh。NSH computed 将读依赖收窄到捕获上下文是否仍有效，普通流式消息/命令投影变化不会不断重新查询目录。只有明确的 `threadModel:true` 可提交；`threadAgent:true` 不代替它。native worker 继续执行实际 hello 能力预检及最终发送边界身份复核。
- [protocol.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/protocol.ts) 将此方法加入原 Bot scope，并仅为此方法把完整 model 纳入回执 target；捕获值深拷贝，调用方在 admission 后修改对象也不能重写原证据。[store.ts](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/src/app/store.ts) 仅接受准确目标和 `{agentChanged:false,loginChanged:false}` + accepted 证据；错模型、畸形 flags 或未知结果均保留 Unknown，不 ACK，不自动重放，并封锁同一 Bot 的后续 mutation。
- 成功回执只显示“请求已受理；执行结果以 Host 后续状态为准”。界面单独保留 Host 当前模型，不乐观改 work row。已受理的同一草稿禁止重复点击；之后只有新的显式用户意图才可提交。关闭/重开不会清除 store 的 Unknown。晚到回执仍消费原 Session/generation/context，不绑定新选择。

当前 native catalog 投影没有暴露官方 `defaultModelOptions`。因此默认模型不推导或显示猜测的目录选项；原有字符串映射可在完整映射编辑器明确查看/编辑。若以后需要目录驱动的默认模型选项，需桥所有者精确补充该只读字段并验证；不从 `currentModelId` 猜测能力。

## 运行证据与视觉结论

独立 [fixture manifest](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/thread-model/nsh.json) 明确 `dependencies:{}`，无 rust 项；运行时相对 import 闭包 17 个 TS/TSX 文件，外部仅 NSH 与内置 buffer。没有 codync-native、Runtime、账户或网络实现参与。使用既有隔离 HOME 工具；日志没有 Rust crate build/cargo check/test/clippy。运行 NSH QuickJS/macOS 自身不等于重跑产品编译或 Remote 测试。

[ThreadModel.test.tsx](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/tests/thread-model/ThreadModel.test.tsx) 共 12 个不同新用例：8 个 schema/identity/catalog/immutable target/late receipt/Unknown 用例，4 个真实 TSX 控件交互。结果分批记录，**没有一次最终全量套件绿测**：

| 调用 | 实际结果 | 修正与边界 |
| --- | --- | --- |
| [thread-model-1.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-1.log) | 10/10，12.7 秒 | 数据与命令断言通过；模型实际查看截图发现 accepted/Unknown 提示在滚动区下方，不能据绿测判视觉通过 |
| [thread-model-controls-2.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-controls-2.log) | 3/4，23.9 秒 | 将回执/Unknown 移到滚动区外后，只验受影响控件及两个新用例，不重跑已过的 8 个模型/协议用例。命名模型、Unknown 重开、缺能力门控通过；新自定义输入用例实际请求仍带原模型 ID，失败保留 |
| [thread-model-custom-3.log](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-custom-3.log) | 仅失败的自定义用例 1/1，11.2 秒 | 拆开自定义输入草稿与目录选择器、增加待提交 ID 展示；测试先按稳定 scroll/input ID 使输入可见，断言实际输入值/待提交 ID，最终断言真实 store payload 为新 ID 和完整字符串映射。早前失败无法单独区分动态选择器耦合与屏外焦点影响，因此不把单一推测写成已证根因 |

12 个不同用例各自都有通过记录；第三次只验证自定义分支，不宣称第三次后再次全量回归。没有第四次或等价重新打包验证。

最终 [结构化证据清单](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/selected-thread-model-evidence.json) 保存当前源码/import 闭包、三次原始日志与四张更新截图的 SHA、23 个冻结变更路径复核、正常 index 与清理阶段完全相同的 SHA，以及未运行/未激活边界。静态 `git diff --check` 退出 0；这不补足类型检查或行为验收。

模型已逐张实际查看更新的 [正常 light](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-light.png)、[800×560 dark](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-dark-narrow.png)、[Unknown 封锁](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-unknown.png) 和 [自定义/JSON 校验](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/thread-model-custom-narrow.png)。正文、选框、固定回执/红色 Unknown 说明、关闭及禁用提交有可读间距，无观察到的相互遮挡。自定义待提交 ID 与非法 boolean 输入同时可见，提交禁用；正文在明确滚动容器内，截图中的上缘内容裁切是该滚动位置，不是完整内容同时展示承诺。自定义字段的完整错误详情仍在滚动正文中。

这些是 NSH macOS 原生视图实际进程内渲染截图；日志明确 WindowServer 截图为空、采用进程内绘制，故不是 WindowServer 实拍、系统屏幕抓图通过、正式 App 同状态或其他平台验收。第一轮图保留 `-before-receipt-fix` 副本，自定义失败图保留 `-before-id-fix` 副本，没有抹掉失败证据。

## 未验证风险与下一步条件

新冻结 native、Remote 导出/配置以及桥新增七项回归源码均 **本轮编译 0、执行 0**。旧生成声明和旧 native 二进制没有重建；旧投影不提供 model 时，产品菜单会安全禁用。因此不能说当前正式 App 已运行新 Rust 模型调用，或真实线程已切换模型。实际执行的是当前 TSX 控件/production store + 脚本 native 边界；没有真实 Host、模型请求、账户恢复、Cloud、SSH、凭据/Keychain、系统 picker/clipboard 或打包。

继承停止条件：统一 check 第三次失败（已写 TSX 静态修正，未类型复验）；Remote 第三次 WouldBlock/析构 panic 后无绿色复验；线程列表 6/6 是旧窄标题修正前结果，修正后视觉仍未复验。这些都没有运行或重置。当前模型控件的新 3 次执行不包含产品 Rust，也不解除任何旧停止方向。

已证事实是准确源码/tree/哈希、独立 JS 用例及上述原生绘制截图。剩余假设是新 native 可编译、宏声明可生成、真实 worker/Host 能力预检及投影按源码执行。至少两条不同后续方向：继续独立 TSX/协议功能覆盖并静态审查精确冻结交付；或由主会话先协调既有编译/Remote 熔断根因与合法验收条件，再安排真正的集成构建和隔离 Host 检验。不能换 filter、入口、线程或直接编译器做等价第四次。

官方依据已只读核对：[NSH v0.8.0 Select 实现](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/crates/nsh-base/src/select.rs)、[NSH 测试 API/运行路由](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/official-nsh-0.8.0/crates/nsh-cli/src/test.rs)、[官方 RunOptions](/Users/Henry/code/Codync/official-electron/apps/desktop/src/renderer/views/chat/RunOptions.tsx)、[官方模型目录类型](/Users/Henry/code/Codync/official-electron/apps/desktop/src/shared/agent-models.ts)、[官方线程模型后端](/Users/Henry/code/Codync/official-electron/host/src/chat/work/thread_model.rs)；实际应用契约见 [冻结 feature-contract](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client/ext/codync-native/feature-contract.md)。

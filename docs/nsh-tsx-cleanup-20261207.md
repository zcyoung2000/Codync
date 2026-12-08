# 旧 Rust UI 清理记录，2026-12-07

清理发生于 codync/nsh-tsx 真实 worktree，不涉及主检出或其他 worktree。删除前逐文件读取并核对 37 份源文件均与 HEAD `e8d854a557babc74d00760ddf9f336c1b9678c96` 字节一致，共 773,431 字节。没有删除未提交唯一内容。保留源码可以用 `git show e8d854a557babc74d00760ddf9f336c1b9678c96:<相对路径>` 读取；恢复时将其写入另一个审阅目录，不覆盖新实现，不改正常 index。

## 判断依据

当前 nsh.json 的 entry 是 App.tsx，dependencies 仅指向三个 ext 模块和官方 nsh-extra。根 workspace 只列 nshm 与三个 ext crate；旧 nsh-client/Cargo.toml 已经不参与该构建。读取旧 lib.rs 可见它通过 native_module 注册整个 Rust App，main.rs 是旧 runner，其余直接 src/*.rs 为该 crate 的模块；新 TSX 入口没有它们的依赖。旧例子和根目录兼容测试操作的是旧 Rust 控件；五份 QA 脚本只调用这些旧测试。Cargo.lock 已不含旧 app 或 qrcodegen，因此无需为删除旧依赖重写锁文件。

## 源码删除清单

| 范围 | 文件 | 数量 | 原因与恢复来源 |
| --- | --- | --- | --- |
| 旧 UI 包 | nsh-client/Cargo.toml | 1 | 旧平台/UI 专属依赖随包移除；上述 HEAD |
| 旧 UI 模块 | nsh-client/src/ 下的 account_journey.rs、bot_template.rs、chat_chrome.rs、chat_ui.rs、lib.rs、local_files.rs、main.rs、pages.rs、remote_actions.rs、remote_chat.rs、remote_chat_ui.rs、remote_conversation.rs、remote_conversation_tests.rs、remote_conversation_ui.rs、remote_feature_tests.rs、remote_qa.rs、remote_transfer.rs | 17 | 只由旧 Rust crate 引用；上述 HEAD |
| 旧 QA 例子 | nsh-client/examples/remote-access-qa.rs、remote-features-qa.rs、remote-features-qa/broker.rs | 3 | 依赖旧 Rust App；上述 HEAD |
| 旧兼容测试 | nsh-client/ 下的 App.test.tsx、CoreChat.test.tsx、HostFlow.test.tsx、LocalInteractions.test.tsx、NormalScene.test.tsx、RealChat.test.tsx、RemoteAccess.test.tsx、RemoteConversation.test.tsx、RemoteFeatures.test.tsx、RemotePairing.test.tsx、UiVisual.test.tsx | 11 | 操作旧控件，避免默认发现误跑；上述 HEAD，熔断记录保留 |
| 专属脚本 | tools/controlled-chat-qa.py、local-interactions-qa.py、native-host-qa.py、pi-agent-probe.py、visual-chat-qa.py | 5 | 仅启动上列旧用例，包含已停止的系统/模型方向；上述 HEAD |

根 Cargo.toml 删除旧包 exclude，改为精确排除 .nsh 与 nsh-client/.nsh 两个生成目录，保留四个活跃成员。独立测试首轮在运行前发现临时 HOME 内下载 crate 被误归父 workspace，此排除修复了生成目录与产品 workspace 的边界；未通过移动测试目录规避失败。更新根 README、客户端 README 和 TSX 架构/状态说明。历史迁移与验证文档只作历史参考，不把旧命令当当前运行入口。

## 可再生产物删除清单

共 8 文件、88,393,255 字节（约 84.3 MiB）：

- .nsh/out 的 app.json、bundle.js、bundle.js.map、bundle.nshc：旧 Bridge 最小烟测输出，其 source 是仍保留的 tests/BridgeFixture.tsx。当前产品 App.tsx 与有效输出目录均不同；可由官方 NSH bundler 再生成，旧输出不作交付。
- nsh-client/.nsh/rust/target/debug 下 nsh-app-codync-native-describe、nsh-app-codync-native-test 及各自 .d：旧未带集合 hash 的 wrapper 可执行文件。已核当前生成 Cargo manifest 使用 nsh-app-codync-artifact-view-8eac9fb5-*，不引用这四份旧输出；可从保留的 native/source 与 NSH 工具链再生成等价包装器。未删除当前 wrapper、生成声明、测试 bundles 或构建缓存。

产物仅在本 worktree 的已知普通文件上精确删除，没有递归清整树。未删除交付 patch、唯一日志/截图、任何真实数据、活跃 worktree 或用户主检出。未改 nshm/**、ext/codync-native/**、official-electron、生产账号、凭据或全局配置。工具隔离器、只读官方截图助手、官方行数工具和 native remote_e2e 所需 relay fixture 准备脚本继续保留。

## 验证停止条件

统一 check 第三次的 native 检查成功，TSX 报 17 处类型诊断；修正已写，正确性仍待获准验证。Remote 第三次扩展候选因 loopback WouldBlock/析构 panic 中止，后续修正只有静态证据。本轮不会用清理、改 filter 或不同入口重跑这些方向。

两条不同的可行后续方向是：继续按冻结源码与生成声明核对 native 依赖且保持 Remote 禁用；或为真正新增的 TSX 功能执行独立结构化与截图验收，不重放旧失败用例。本轮选择后者推进线程列表能力，结果追加在整合记录。

## 本轮结果

新线程列表方向第三次执行 6/6 通过；模型查看真实截图后发现窄窗口长标题裁切，局部尺寸/截断修正已写，但不进行等价第四次验证。不能把该用例通过说成当前视觉通过或统一类型检查通过。所有 53 个桥拥有文件与冻结聊天 tree 仍逐字节相同，正常 index 未变，git diff --check 通过。完整运行范围、原始失败与截图判断见 [整合记录](nsh-tsx-integration-20261207.md)；逐文件源摘要及日志/截图摘要见 [机器记录](/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-tsx/cleanup-and-thread-list-20261207.json)。

# U4a.3 / U4a.4 — Work 分组投影审入与 TSX 接线

## U4a.3：可复核的 Git 交付

- 审入前集成 HEAD 和远端 `origin/codync/nsh-tsx`：`214cfd46559779ad0f8ac551ef65bd443ef391b6`。
- 冻结来源：`codync/native-work-projection-u4a2-20261208`，commit `61c54266288e627c21ce5dddf406864b3cf25773`，直接 parent `3fb761ae9193e84c7655ababad3c3cfed531a4d0`。
- 实核 parent 到集成 HEAD 的 `nshm/**`、`nsh-client/ext/codync-native/**` 无差异；仅对冻结提交的三路径增量 cherry-pick，无整分支 merge、无 owner 树复制。
- 审入提交 `f488f167a5bdacbba05df39e2b8409e8385907cc` 已普通 push；随后 `ls-remote` 确认该 SHA。
- 开始时仅存在未跟踪的 `docs/nsh-tsx-remote/`，保持原状。未修改 native owner 的旧 18 路径或 queue 工作树。

| Git blob 路径 | SHA256（与转交 manifest 全等） |
| --- | --- |
| `nshm/src/bridge/projection.rs` | `287418541228fe1e6296690e4e7b4b9f8cb83f7d44372f87ec68d22d7b7f31f9` |
| `nsh-client/ext/codync-native/work-projection-contract.md` | `e7139153f535829c916985c451c0a55b8d114bb13ea16c0c983d9de7b1b88047` |
| `nsh-client/ext/codync-native/feature-contract.md` | `fa8ced93f2c9dd849fcb2d5ec9d64ce12e9391cc3a0025f5e96b91056ca0df57` |

主会话随后澄清：本阶段未提供独立 HANDOFF/manifest/patch 文件目录，原“按 HANDOFF 核”要求不准确；三路径 SHA256 即已交付 manifest，契约在 commit 内。报告中的 patch SHA `097e04ec38392bd24d7cddee479932920d1e68853bf4fb37aee31d0766409ad9` 没有生成格式，不作为可复现 patch 文件证据，没有猜测格式重建。

原生静态审查：新增字段仅 `ownFolder` bool、`folder` string/null、`worktree` null 或成对 string branch/path、`endedAt` integer/null；无任意对象透传。Host work 顺序、200 行、16 KiB/Bot、2 MiB poll 及预算 fallback/截断原逻辑未变。3 项 native 测试仅源码，执行 0。

## U4a.4：原版映射与兼容

官方依据：`official-electron/apps/desktop/src/shared/work.ts` 的 `normalizeWork`、`threadSections`、`lastActive`、`wherePath`；`renderer/views/ThreadsPage.tsx` 的分组和独立排序偏好。NSH 依据：本地 0.8.0 `website/docs/lists.md`、`website/elements/menu.md`，现有生成声明的 List、computed、Storage、MenuItem；没有生成新 bindings。

| 行为 | 当前接线 |
| --- | --- |
| 元数据与缺省 | `features/chat/thread-list.ts::threadMetadata` 单独归一公开字段，保留原始 task/owner 给已有动作。ownFolder 缺失=false；folder 缺/空=null；worktree 必须成对；request 不变 routine；managedWorkspace 不提供展示 cwd；不推断目录 |
| 文件夹分组 | routine（owner + source.id，缺 id 用 title）→ ownFolder → 非 Bot cwd 且无 live worktree 的 folder → recent；文件夹名取路径末段，完整路径仍作 key；needsYou 始终独立置顶 |
| Bot / computer | Bot 顺序沿 roster，plain 合并“无 Bot”；收集归档行也按 roster owner 遍历，避免只有旧行的 Bot 被排到尾部。电脑组沿 roster 中名称首次出现，不按名称排序 |
| 排序 | 状态与活动排序可组合；活动键 `endedAt ?? startedAt ?? createdAt`，0 有效，不读 updatedAt；同键沿 Host/roster source order |
| 偏好 | 旧 `threadOrder=status/created` 保留为是否状态优先；新增独立 `threadActive`，缺失=false 保持旧行为。扩展 grouping 枚举但仍接受 bot/none；折叠 key 上限扩至 16 KiB 以容纳完整目录身份，不截短路径。读取完成、完整校验、按字段合并早期编辑和 generation 保存逻辑保持 |
| 电脑上下文 | MainWindow 沿已有 global `hello` read 获取 name，以 computed Session/generation/页面身份控制读取；普通 poll 不重复发请求。当前是单 Session，所有行使用所属 Session 的 name；没有 Bot 名兜底。读取中/失败/缺名不造电脑组，保留已选偏好，显示最近工作；有显式刷新入口 |
| partial | poll roster/budget、Bot/config/task truncated、workTruncated 标记呈现为部分工作；被标记条目的路径不作精确 folder/routine 分类。当前完整行仍可分组，不能称完整分组集；历史页末页也不掩盖 partial |

`hello.name` 的既存白名单证据在 `nshm/src/bridge/features/schema.rs::read_value`。本次没有新的 native computer 字段。name-event 即时传播与 `computer.name` fallback 未接通，统一计划 U4a.5 保留具体依赖；UI 表明名称来自最近读取、更名后显式刷新，不能把这个阶段说成实时多电脑支持。

## 验证边界

- 已执行：只读 Git parent/范围/差异/hash/远端核对、源码静态审查、`git diff --check`。
- 新增测试源码：5 项线程模型（字段/分组/组合排序/roster order/partial）和 2 项偏好兼容；已存在 UI 排序菜单选择器随文案更新。全部执行 0；没有换 filter/入口运行旧目标。
- native 新增 3 项测试执行 0；此前 queue 11 项、历史等验证状态未扩大。
- 未运行：build/check/fmt/test/Host/Remote/UI/截图；没有生成绑定、没有系统操作。真实 Host、磁盘持久化、电脑名刷新、布局/菜单和分页仍未验收。Remote 继续 disabled，截图 runner 不重试。

交付状态为“源码静态接线待验收”，不是运行通过或全项目完成。

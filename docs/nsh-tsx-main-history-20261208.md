# 主聊天分页 TSX 状态层

最终 native 交付与 TSX 窗口/journal 接线已进入集成分支，运行验收尚未完成。下文“初始阶段”保留旧候选与历史测试事实，不能据此宣称最终接线已运行通过。工作线程的 `threadHistory` 不参与本实现。

## 最终冻结契约接线（静态实现，运行 0）

交付 `main-history-window-final-delivery/main-history-window.final.increment.patch` SHA-256 为 `5d17c1d9e01013defadcd908a8f4848dc131c56337b9f5ccae239f9b39eae7bd`。独立检查 Git 实际父链：`0471473` 的直接父是 `247b2c1`，`de6c87c` 是累计增量基线，不是最终提交的直接父。集成原 HEAD `27198a4` 没有 typed-read 前置；按最终 HANDOFF 的精确链 cherry-pick `de6c87c,d1571c5,467ad39,247b2c1,0471473`，未混用中间材料或重复应用累计 patch。对应集成提交 `ed4e871,6a3557f,c64c0b3,b9ac22d,3b61461`，已普通 push；原生 owner 树未编辑。最终 8 个变更文件与 63 个其余输入共 71 hash 全匹配 manifest；typed-read 前置路径与集成祖先一致。该审计不等同编译或行为验证。

- 请求仍是 `read('mainHistory',{generation,botId,cursor:{botId,historyGeneration,beforeSeq},limit:100})`；Store 注入并核对 Session/bridge generation/request/context，scope 为 `{kind:'mainHistory',botId,cursor}`。
- value 精确消费 `target:{botId,historyGeneration}`、顶层 `windowId/updatesThrough`、`entries/removedIds/exhausted/nextCursor`。起始游标只取同一 poll 的 `history.window`，不取 raw beforeSeq、raw exhausted、trace 或 TSX min。200 行集合截断不再封锁分页。
- `windowId` 标识成功装载窗口，成功 refetch 即使漏看 loading 也替换旧页；失败重载保留窗口与 cursor，更新请求代次并取消旧 pending。静态实核 `projection.rs:main_history_window`：window.historyGeneration 为当前请求代次，失败重载并不冻结该字段，只有 windowId 保留。
- Store 每次有效 poll 通知长寿命 Conversation，消费各 Bot 的连续 journal；无需页面渲染驱动同步。其他 Bot 记录推进水位，不跨 Bot 合并；新增窗口外旧行不形成断开的历史。按 ID/seq/rev 保留旧页更新和撤回墓碑；缺 rev 的撤回直到成功新窗口才可解除。
- 页领先 poll 时暂存，等待连续更新达到 updatesThrough，在同一 20 秒 read 预算内完成；超时保留当前历史和 cursor，可显式重试。合并回放读取期间事件，并保留更晚版本及墓碑。
- droppedThrough 越过已消费水位、overflow、sequence 缺口、invalidate 或 ID/seq 冲突取消旧 pending 并递增本地 serial；有可信窗口则重基，无可信窗口保留旧展示并标记 stale。重基前迟到页不能应用。没有自动重新请求页或 action ACK。

本次更新 `tests/main-history-state` 的状态与实际 Store/Conversation 夹具，覆盖上述路径；**执行 0**，没有换名、filter 或入口重新运行该已达三轮的目标。最终 native 新增 7 回归函数也执行 0；typed-read 前置测试同样未由本线程运行。仅做源码/内容 hash/提交范围和 `git diff --check` 审查。未运行 build/check/fmt/Host/Remote/视觉 runner，既有 rustfmt 未通过及全部熔断仍保留。真实生成绑定、跨页 SSE、实际 Host 和视觉/E2E 仍未验收。

## 初始阶段依据与历史记录（以下不代表最终运行验收）

## 原版行为与对应实现

原项目路径根为 `/Users/Henry/code/Codync/official-electron`，本轮只读核对：

| 原源码 | 原版行为 | TSX 对应 |
| --- | --- | --- |
| `apps/desktop/src/renderer/store/bot-store.ts:832` | refetch/末页时暂停翻页；从已持有完整 entries 的最早有效 seq 向前读 100 条，原始页小于 100 条即末页 | 每窗口只允许一个请求；页结束取 native 返回的 raw-page `exhausted/nextCursor`，不取可见消息数量 |
| `apps/desktop/src/renderer/client/host-client.ts:294`、`host/src/api/bots.rs:256`、`host/src/store/entries.rs:245` | `history(botId,beforeSeq,limit)` 使用严格 `seq < beforeSeq`，从旧到新返回；history 不含已撤回条目，撤回由增量事件传播 | adapter 校验 owner、正安全整数 seq、顺序、唯一 ID、预算与游标前进；只合并实际收到的更新或 tombstone |
| `apps/desktop/src/renderer/store/bot-mirror.ts:327`、`:372` | entries 按 Bot 保留；按 ID upsert，旧 revision 不盖新 SSE；确认 nonce 替换本地消息 | 页缓存按 Session/Bot 隔离；按 ID 合并并保留新 rev；确认 nonce 后隐藏相同 optimistic 副本 |
| `apps/desktop/src/renderer/store/bot-sync.ts:545` | refetch 暂停更早页并保留旧窗口；catch-up 完成后移除未重新交付的旧消息，保留本地待发送消息 | 失效读取中的旧页；成功 refetch 完成时清旧页；选择中、失败或离线不误清缓存 |
| `apps/desktop/src/shared/mirror-window.ts:33` | 未持有且低于已载入 floor 的旧 SSE entry 不可任意插入，否则最早 seq 会掩盖缺口 | 不从截断 messages 取 min 覆盖可信 cursor；旧缓存更新完整性仍依赖 bridge |

`beforeSeq` 从完整、已确认交付窗口的最早有效 seq 派生符合原版行为。本阶段没有把局部可见窗口当作完整窗口：当前 native 的 `history.beforeSeq` 来自原始 history，但 `messages/traceMessages` 各自仅投影末 200 条，且单条也可被 16 KiB 预算截断。adapter 对集合或单条截断均保留临时拒读保护，以免跨过未交付的消息。这是安全过渡，不是最终产品限制；仍须可信 initial page/cursor 才能恢复截断后的正常分页。

## 集中候选映射与待冻结项

- 通用 Store 保持现有 Session ID、generation、request、context 和读取前后选择身份校验；新增 Bot-scoped `mainHistory` 及精确 scope 校验。
- 候选请求为 `mainHistory({botId,cursor:{botId,historyGeneration,beforeSeq},limit:100})`，Store 注入真实 generation。
- 候选 scope 为 `{kind:"main",botId,cursor}`；候选 value 为 `{target:{botId},entries,exhausted,nextCursor}`。
- `historyGeneration` 必须来自 native；可信首窗口/首游标、首屏/末页、refetch 完成标志和旧页 SSE/removed 传播尚待 owner 冻结。当前 adapter 只合并 poll 明确带来的 row 或 tombstone，不能证明缓存的旧页会持续收到所有事件。
- 页状态保留加载窗口、原 cursor 与错误，失败不自动重试；现有错误按钮可显式重试更早页。迟到页不跨 Session/Bot/selection/history generation 合并。整页冲突不会先部分改写缓存。

## 实际验证与限制

独立 NSH 0.8.0 QuickJS 夹具运行三轮：8/8、11/11、最终 14/14；最终日志为 `.nsh/validation-tsx/main-history-state-3.log`，exit 0。第三轮包括最后缓存细化，覆盖保留超过 200 条的实际页数据、窗口移动、revision/tombstone、nonce、失败显式重试、refetch 替换/失败保留、Session/Bot 隔离、并发失效、整页原子拒收、截断保护和生产 Store/Conversation mock 接线。此方向已达三轮，不再次运行。

运行前核读匹配版本 `website/docs/testing-and-trace.md`、`reactivity.md` 和 CLI `test.rs`。fixture 固定 `=0.8.0`，`dependencies:{}`，无 Rust/root 配置；20 个相对依赖输入的外部 import 仅 `nsh`、`nsh/test`、内置 `buffer/crypto`。测试不调用 `open()`、系统 Picker、Host 或网络；实际日志无 crate/headless runner 构建。`git diff --check` 通过。

没有改 native owner 目录，也没有运行统一 check、旧历史测试、Remote、Host、UI 或截图 runner。本阶段只证明 TSX 状态和脚本边界；没有最终类型/生成绑定/真实分页/SSE/E2E 或视觉验收。Remote 继续禁用。下一步按冻结桥精确调整集中 adapter，再在合法解除阻断的条件下验收实际绑定及完整窗口，不绕过既有熔断。

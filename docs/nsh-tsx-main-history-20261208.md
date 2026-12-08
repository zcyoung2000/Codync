# 主聊天分页 TSX 状态层

本阶段完成独立页状态及 Store/Conversation 接线，尚未完成真实主聊天分页。`mainHistory` 的请求和返回映射是集中封装的候选，当前集成 native 尚未导出它；不能把 mock 通过当作冻结契约或 Host 可用证据。工作线程的 `threadHistory` 不参与本实现。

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

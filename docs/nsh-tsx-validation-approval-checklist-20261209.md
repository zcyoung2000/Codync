# NSH TSX 门禁解除与完整交付验证清单

日期：2026-12-09
目标分支：`codync/nsh-tsx`
编写时基线：`bfb271a9d13f8262b01a96679d5c9d2e34dacb9c`（本文件创建前 HEAD 与 upstream 一致）。
状态：仅供逐批审批；本文件没有解除、重置或修改任何门禁。本轮没有运行下列候选命令。

## 审批原则与禁令来源

### 用户明确禁令

用户本轮原话：“历史验证熔断仍然有效；这条‘交付完整app’未明确授权具体被冻结的测试/build/check/fmt/Host/Remote/UI命令，不可擅自解冻或换等价入口。”本轮又要求：“不运行这些命令、不修改门禁。”因此完整 app 的目标本身不是任何验证命令的授权；以下批次须逐批、逐命令获明确授权。

### 计划/项目规则

- `docs/nsh-tsx-unified-development-plan-20261208.md:160-165`：统一 check 与 Remote/Connector-WebHook 等目标的历史预算不可自动重置；禁止用换名、filter、fixture、包入口或直接编译器做等价重跑；验证前需审查完整依赖闭包、副作用，禁止真实生产 Host/账户/凭据/Remote activation。
- `docs/nsh-tsx-unified-development-plan-20261208.md:37,53,61,102,142,150`：统一 check 已三次失败；聊天/线程、Workflow 与截图方向各有独立失败或停止条件；进程内截图不代替系统截图；包装安装未验收。
- `README.md:23`：不得针对或停止生产 Host；Host 联调必须用获准的 loopback 端口及临时 `CODYNC_HOME`。
- `nsh-client/README.md:21-25`：UI 改动需真实渲染审阅；统一 check、混合测试和 Remote 已到停止条件；不得以 cargo check、直接 TypeScript 编译或改过滤器作等价重试；当前没有最终产品包。

### 自动熔断/历史证据（不是新的用户授权）

- `docs/nsh-tsx-integration-20261207.md:82-91`：第三次 `nsh check` 失败，存在 TSX 诊断；后续静态修复没有类型复验。第四次 check 或直接 TypeScript 编译均未获准。
- `docs/nsh-tsx-cleanup-20261207.md:30-38`：统一 check 第三次退出失败；Remote 第三次中止；线程列表方向第三次后发现截图问题，不允许等价第四次。
- `docs/nsh-tsx-connector-webhook-20261208.md:27-35,46-50`：Connector/Webhook 已运行三轮，其中有失败；本清单不请求该方向的旧测试复跑。
- `docs/nsh-tsx-unified-development-plan-20261208.md:162`：截图 runner 两次拒绝，既有目标不以改参数、filter 或入口重试。

**审批措辞建议：**用户若要批准某一历史熔断方向，需明确授权“哪个工作树、当前 HEAD、以下完整命令、至多执行几次、输出路径、对应历史预算的处理方式”。若只批准新建、未运行的专用 target，应只执行该 target；不顺带跑 unified check、Remote、生产 Host 或全套测试。一个批次完成/触发停止条件后需重新申请下一批。

## 最终审批边界

以下是**可以精确提交给用户逐项决定**与**当前不可作为普通审批项**的分界。列入可审批不等于已获授权；本文件中的命令仍未运行。

### 可精确请求逐项授权

| 项目 | 精确范围 | 前提与授权边界 |
| --- | --- | --- |
| NSH 统一检查 | V1 第 1 条：`cd <当前集成 worktree>/nsh-client && ~/.local/bin/nsh check` | 历史第三次失败后的冻结项。只能把这条完整命令、当前完整 HEAD、一次运行上限和日志位置作为单独的“明确解冻”请求；不与单测、格式检查或其他 target 捆绑。 |
| Native typed-feature 窄单测 | V1 第 2 条：`python3 tools/isolated-nsh.py cargo test -p codync-nshm --lib bridge::features::tests::` | 只在当前集成 worktree 的隔离 helper 下运行该精确过滤；请求中列明隔离输出目录、实际 HEAD 与一次运行上限。不得扩展至 Remote 或全量测试。 |
| Native 格式只读检查 | V1 第 3 条：`cargo fmt --manifest-path nshm/Cargo.toml -- --check` | 属既有 fmt 禁门，必须单独明确解冻；不自动格式化、不与单测授权捆绑。 |
| 专用 Network 单测 | V2 命令，仅在 `tests/network/NetworkPage.test.tsx` 及其隔离 fixture 已创建并审阅后 | 这是新 target，不是现成可执行覆盖。先审阅目标源码/依赖闭包，再对该单一命令、当前 HEAD、输出目录和一次运行上限请求授权；不得运行 `Features.test.tsx` 或扩大至整套 UI。 |

其中 V1 的三条分别涉及历史冻结，用户必须逐命令决定是否解冻。即使其中一条获批，也不解除其它门禁；若审批方只授权源码准备而未授权运行，则只建立/审阅专用 target，不执行命令。

### 当前不可作为普通审批项

| 项目 | 当前排除理由 | 恢复为可审项的条件 |
| --- | --- | --- |
| Host smoke / Host E2E | 临时 `CODYNC_HOME`、loopback 端口和已知 binary SHA 不足以隔离启动副作用；Host 会启动 network/background/analytics，且不能据此排除 Keychain 访问。另有 E2E 引用缺失的 `nshm/tests/HostE2E.test.tsx`。 | Host/runtime owner 提供可审计的禁外网、禁 analytics/background、禁 Keychain 模式及 cleanup 证据；E2E owner 明确 fixture 的来源/维护范围；核实 binary 来源、版本、hash 后，再形成新的精确命令供审批。不得要求用户先盲批 Host 启动。 |
| `Features.test.tsx` 整文件 | 文件包含 Remote fixture 页面（`../remote/RemoteFixture.tsx`）及旧截图输出路径；不满足无 Remote 且不应覆盖旧证据。 | 不以 filter 或改入口复用该文件。需另建无 Remote、独立 fixture/output 的专用测试目标，并先审依赖闭包及 runner 是否与被冻结截图目标等价。 |
| 现有 UI/screenshot runner | 历史拒绝/停止预算仍有效；换尺寸、filter、参数或入口重试不构成新授权。 | 提供经过审阅、与旧 runner 不等价的机制及逐路由目标；再针对新 target 请求授权。 |
| 打包、安装及启动 | 产物生成、安装和启动分别有构建/文件写入/运行副作用；启动还依赖 Host/runtime 隔离，不能由测试授权推导。 | 前序类型/构建门禁获批并通过后，单独批准精确架构、当前 HEAD、唯一输出/安装路径和停止条件；启动另需满足 Host/runtime 隔离条件。 |

**边界结论：**本次不把 Host、缺失的 Host E2E fixture、`Features.test.tsx` 整文件或历史 screenshot runner 放进普通可审批命令列表。前两类须 owner 先解决隔离/fixture，后两类须新建并审阅独立目标；Remote fixture 和旧截图路径均保持不触碰。此分界只定义后续审批准备，不改变任何门禁状态。

## 验证工作树与共同隔离规则

- 所有 TSX/native 集成命令限于当前 worktree：`/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50`。执行前记录实际 branch、HEAD、upstream、`git status --short`；以下基线需由批准时 HEAD 替换，不能沿用旧 SHA。不要在主检出或 native owner 的旧树执行。
- 保留未跟踪 `docs/nsh-tsx-remote/`；不得读取、stage、移动或清理。不得访问/改动 e5 owner 树、其 18 个旧 native 路径或其他隔离 worktree。
- 无 Host 的 TSX fixture 只用合成数据。Host 批次用正式项目已有 `nshm/src/host_smoke_test.rs`：每个测试以 `TcpListener::bind("127.0.0.1:0")` 取得临时端口，启动 Host 时显式 `--bind 127.0.0.1`，并给 Host 新建独立临时 `CODYNC_HOME`；析构时终止该子进程并删除该临时目录（源码 `nshm/src/host_smoke_test.rs:16-30,34-60,434-460,548-578`）。不得固定复用用户端口、监听 `0.0.0.0`、连接已有服务或复用生产数据。
- `tools/isolated-nsh.py:14-41` 可为命令生成留在 `.nsh/validation-native/` 的隔离 HOME/CODYNC_HOME 与 `127.0.0.1` 临时端口，并移除 `CODYNC_*`、云/模型等凭据环境变量；它保留只读 toolchain cache。使用它的批次必须把这类审计输出目录列入批准范围。此 helper 不代表所有 UI runner 都可安全或无副作用。
- Host 响应、日志、截图只写各批次独立的新 `.nsh/validation-*/<run-id>/` 目录；禁止覆盖历史原始证据。结束后只由测试 harness 清理自己创建的临时 Host home；不得执行广泛 `rm -rf`。

## 分批最小验证建议

下列命令全部是**候选审批项**，不是运行指令。每批必须独立批准；精确命令不在授权范围内不得附带执行。

### V1 — 当前 TSX/native 类型与窄单测

**工作树/基线：**上方集成 worktree；执行时记录当时的完整 HEAD。Native owner 树不参与。
**候选命令：**

```sh
cd /Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client && ~/.local/bin/nsh check
```

```sh
cd /Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50 && python3 tools/isolated-nsh.py cargo test -p codync-nshm --lib bridge::features::tests::
```

```sh
cd /Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50 && cargo fmt --manifest-path nshm/Cargo.toml -- --check
```

**覆盖：**第一条由 pinned NSH `0.8.0` 执行本 app 本地 crates 的检查及 TSX 类型检查；第二条只过滤 `bridge::features::tests`，覆盖 typed read/action、schema、身份及 receipt contract 单测，不匹配 `remote_lifecycle_test`；第三条只检查 `nshm` 源格式，不写格式化结果。`nsh check` 历史第三次失败；第三条属于既有 fmt 禁门。它们需分别批准，不能以批准单测自动批准 check/fmt。
**停止条件：**任何命令扩展到 Remote 测试、全工作区测试或不同 target；发现环境凭据/非隔离路径；任一失败立即保留完整日志并停止该批，不换过滤器重试。若无新的合法依据，计划中的历史熔断继续生效，即使用户已授权另一条命令。

### V2 — 新增 TSX 行为单测（只限新增专用 target）

**工作树/基线：**同上；基线必须是含目标实现及专用回归测试的具体 TSX HEAD。当前 Network 专用 UI fixture/test 尚未建档，故先建立并审阅测试 target，不能把其他通用页面用例冒充 Network 覆盖。
**候选命令：**

```sh
cd /Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client && ~/.local/bin/nsh test tests/network/NetworkPage.test.tsx --target macos
```

**覆盖目标：**新建的 NetworkPage 专用 fixture：public/private/relay 的精确 mutation body、relay 空值门控、Enter 单次提交、invite 重新生成、刷新失败不保留旧码、关闭/卸载后丢弃迟到结果；fixture 不连真实 Host、不发网络请求、不触碰 OS 凭据。当前文件路径是新增目标，创建之前该命令不可执行。
**停止条件：**runner 试图访问用户 Host/账户、生成绑定、截图或系统 UI，或者依赖闭包超出批准 target，立即停止；任何失败不改 filter 重试。此前截图 runner 拒绝的历史预算不因新增 target 自动解冻。

### V3 — Host 集成验收（待 owner 隔离确认，不是普通审批项）

**当前结论：**暂不向用户请求批准以下 Host 命令，也不执行。已有 `nshm/src/host_smoke_test.rs` 的用例确实分配 `127.0.0.1:0` 并创建临时 `CODYNC_HOME`（`:34-60,434-460,548-578`），但这只隔离 Host 本地数据，不构成网络/凭据/密钥链沙箱。Host 启动调用 `network::start`、background worker、`analytics::host_started`（`official-electron/host/src/main.rs:589-600`）；无法据临时 home 证明无外连或 Keychain 访问。

当前安装 Host 路径为 `/opt/homebrew/bin/codync-host`（指向 `/Applications/Codync.app/Contents/Resources/codync-host`），观察到 binary SHA-256 为 `176c7a7f8c6e2dfcc5114e607fa0dd16130f53a93473d603524d31c4f681258b`。锁定 hash 只证明二进制身份，不消除 startup side effects。

现有真实 UI E2E 也不能直接开：`nshm/src/host_smoke_test.rs:510-518` 从 `nshm/tests/HostE2E.test.tsx` 读取并临时启用测试，但该路径当前不存在。不要以临时造同名文件或从其它路径复制来绕过 owner/fixture 审查。

**Owner 解锁条件：**Host/runtime owner 先证明或提供明确可审计的隔离模式：禁用 analytics/background network/外网和 Keychain 的精确配置、隔离目录/端口及 cleanup 方案；修订或重新交付 UI E2E fixture 的 owner 与范围；提供匹配 Host binary 的来源/版本/hash。完成后把 exact test、binary、side effects、数据目录、loopback endpoint 写回本节，再单独向用户申请 Host 命令。未满足之前本批没有可批准命令。

### V4 — 真实 NSH/macOS UI 与视觉目标

**工作树/基线：**同上；本机 macOS，NSH `0.8.0` pinned CLI；先只授权目标页面和视图状态，不把测试全目录或 screenshot suite 一并放行。
**候选命令：**

**整文件排除：**不要审批/运行 `tests/visual/Features.test.tsx` 整文件命令。该文件在 “populated domain and remote fixture pages” 用例中打开 `../remote/RemoteFixture.tsx`，并使用既有 screenshot 输出路径；因此它既不是无 Remote 批次，也会触及旧截图方向。不能因其余用例看似有关就运行该文件或用 filter 避开 Remote。

**首批目标：**Shell 主窗口的启动/连接/离线与页面导航；Bots roster/editor；主聊天首屏/发送状态；Threads list/transcript/queue；Workflow canvas；Routine editor/list；Extensions 安装/Unknown；Library 预览；Settings/Usage/Network。每个目标须先建立自己的不含 Remote 的 fixture/test target，并指定测试名称、窗口尺寸/状态、捕获截图类型及数据来源。Network 专用 UI 测试按 V2 单独审批。

**审批和风险：**官方计划记录 screenshot runner 两次拒绝（`docs/nsh-tsx-unified-development-plan-20261208.md:138-142,162`），现有整文件 target 不可审批。需先由主会话确认新的、与被拒 screenshot runner 不等价的合法 UI 机制及逐路由测试清单；不可换尺寸、filter 或参数把旧 runner 再跑一次。
**停止条件：**无稳定定位/窗口尺寸、截图来源无法确认、只得到进程内图却声称系统截图、真实窗口 runner 再拒绝、触发任何设备/账户/OS permission 提示；立即停止，不扩大目标。

### V5 — macOS 交付包、隔离安装与启动

**工作树/基线：**同上；本次清单基线短 SHA `bfb271a` 只用于构造不冲突的示例目录名。实际执行前必须换成批准的完整 HEAD。只在当前 macOS/当前架构构建；不签名/公证、不覆盖旧 app、不安装到 `/Applications`。
**候选命令（需 V1 类型/构建门禁获批且通过后才可申请）：**

```sh
cd /Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/nsh-client && ~/.local/bin/nsh package App.tsx --target macos --arch arm64 --out /Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-package/bfb271a --id dev.codync.desktop.nsh.validation.bfb271a --name "Codync Validation"
```

NSH 0.8.0 packaging 文档确认 `--out`、`--id`、`--name`、`--arch` 和 `--target`（`.nsh/official-nsh-0.8.0/website/docs/packaging.md:79-94`）；按 `nsh-client/nsh.json` 的原生产 ID `dev.codync.desktop.nsh` 改用 validation 后缀，使 NSH app storage 不和正式 ID 复用。预期产物：`.nsh/validation-package/bfb271a/Codync Validation.app`（实际名称以工具输出为准）。仅在目标不存在时复制：

```sh
ditto "/Users/Henry/.codync/worktrees/c8a43516-6e4f-4d1a-9e21-a08b2ecd7041/c39a9eff-ec08-454e-a921-789a5b444f50/.nsh/validation-package/bfb271a/Codync Validation.app" "$HOME/Applications/Codync-Validation-bfb271a.app"
```

安装位置是用户级 `~/Applications/Codync-Validation-bfb271a.app`，不得覆盖既有路径；若存在则停止并请求新唯一目录。实际启动另需 V3/V4 获批的隔离 Host 和 runtime 注入方案，不能仅因包已生成便打开联网或读取生产数据。
**停止条件：**package 触发未批准的 code signing/notarization、访问网络凭据、尝试覆盖 app 或使用正式 Bundle ID，立即停止；产物不签名、不发版、不上传。

## 当前建议审批次序与退出条件

1. 先审批 V2 是否可新增独立 Network fixture/test 源码；之后是否执行该精确命令须再单独批准。V1 的 unified `nsh check` 属第三次失败后的历史熔断，不能将“审批一般测试”视为解冻。
2. Native contract tests 可按 V1 精确过滤申请。Host 批次 V3 当前不得向用户作普通审批请求，先由 Host/runtime owner 解决 analytics/background network/Keychain 与缺失 fixture 风险。
3. V4 现有 `Features.test.tsx` 整文件因含 Remote fixture/旧截图路径不申请；screenshot runner 因历史拒绝保持冻结。先交付逐路由、无 Remote 的新 target 和获认可的非等价运行机制，再逐项申请。
4. V5 package/install 是 build 与安装副作用，需类型/原生验证允许、具体架构和产物路径获批；正式发布另需签名/公证/发布流程授权，本清单不涵盖。
5. 任何失败、超时、runner refusal、意外外网/凭据/真实数据、scope/身份不一致或新增副作用，立即停止当前批次；保存原始 stdout/stderr、exit code、实际 HEAD、工作树状态及临时目录清理结果。不得自动重试、换入口或将部分通过表述为完整验收。

此清单仅为审批准备材料；不代表用户批准任一命令，也不替代统一计划中各阶段的功能完成定义。

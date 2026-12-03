# Codync NSH 桌面端（迁移中的独立客户端）

这是完整功能迁移中的独立 NSH Rust 桌面客户端，尚未替代官方 Electron。官方代码快照保存在上层 `official-electron/`，完整迁移清单见 `../docs/nsh-migration-plan.md` 与 `../docs/nsh-migration-inventory.md`。

## 环境与本地运行

使用最新 NSH 稳定版（本基线 `nsh 0.8.0`）和 Rust toolchain：

```sh
~/.local/bin/nsh --version
~/.local/bin/nsh update stable
cd nsh-client
~/.local/bin/nsh run
# 或直接通过 NSH 的原生 macOS runner：
cargo run
```

`nsh run` 在 macOS 上打开 AppKit 窗口，并监视 Rust 变更；`cargo run` 也启动同一原生窗口。

## 本机 Host 联调

使用官方 Rust `codync-host`，不复制 bot agent 业务逻辑。集成层 `../nshm/` 通过官方本地 API 和 catch-up + live SSE 协议通信。

```sh
# 若已安装 Host，Codync NSH 会连接默认 127.0.0.1:19222 与 ~/.codync/token。
# 可选开发覆盖：
CODYNC_PORT=19223 CODYNC_TOKEN_FILE="$HOME/.codync/token" CODYNC_HOST_BIN="$HOME/.local/bin/codync-host" ~/.local/bin/nsh run
```

支持变量：

- `CODYNC_PORT`：本机 Host port，默认 `19222`。
- `CODYNC_URL`：完整的本机 loopback Host base URL（例如 `http://127.0.0.1:19222`）。出于官方 Host API Bearer 安全约束，客户端拒绝向非 loopback 地址发送 token；访问远端 Host 请先建立本机 SSH 端口转发再连 `127.0.0.1`。
- `CODYNC_TOKEN_FILE`：本机 Host bearer token 文件，默认 `~/.codync/token`。
- `CODYNC_TOKEN`：测试时的进程环境 token 覆盖；不要提交、写入日志或放入 shell history。生产版须改用系统 Keychain / Credential Manager / Secret Service 封装。
- `CODYNC_HOST_BIN`：Host 命令路径，默认 `codync-host`；`＋` 启动按钮仅在本客户端未检测到现有 Host 时启动一个绑定 `127.0.0.1` 的受管前台子进程，停止按钮仅停止本客户端启动的进程，绝不接管或停止已有系统服务。这不是产品级后台 service lifecycle，也不含安装/更新/日志管理。

## 验证

```sh
# 从仓库根目录运行 Rust workspace 检查与测试
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# NSH headless shell 检查与 macOS 打包
cd nsh-client
~/.local/bin/nsh check
~/.local/bin/nsh test App.test.tsx
~/.local/bin/nsh package --target macos --arch arm64 --out .nsh/out
```

`nshm` 的协议适配器也独立运行检查：

```sh
cd ..
cargo fmt --manifest-path nshm/Cargo.toml -- --check
cargo test --manifest-path nshm/Cargo.toml
cargo clippy --manifest-path nshm/Cargo.toml --all-targets -- -D warnings
```

NSH Rust app crates (`nsh-core`, `nsh-base`, platform crate) 的版本必须与 `nsh --version` 一致。

## 功能边界声明

账号、手机配对与 Cloud / Relay 页面已接入官方 Rust `RemoteRuntime`，不是占位页：页面会使用官方账户配置、系统浏览器 OAuth、NSH 独立 callback scheme、设备登记/退出、官方 Host 配对二维码/审批/撤销、Cloud 状态/启停、账户电脑目录、公钥 pinning、账户电脑的加密 Relay 握手及事件订阅。Host pairing 可由官方配对流程建立；自定义私有 Relay URL/令牌设置和 NSH UI 中发起的 Direct 电脑连接尚未实现。任何登录、授权和连接状态只从真实 protocol worker 快照读取；隔离测试未连用户账户或手机。构建/模拟环境不会伪造二维码或设备状态。配对二维码过期后 UI 不再展示二维码或短码；主动清除配对码前会明确确认，清除只移除本机显示，不会撤销 Host 端凭据（Host 按官方到期时间使其失效）。手机直连仅对 NSH 自行启动的 Host 显示可操作开关；确认取消不会提交变更。Host 子进程启动但尚未确认就绪时，UI 显示“尚未确认就绪”及最近请求的监听范围，不声称监听已生效；外部管理 Host 不会被重启或修改。

真实账户登录/回调、iPhone 扫码、配对短码复核/批准、Cloud Relay 远程可达性、加密远程消息、睡眠/唤醒断线恢复和撤销尚未实机验收。远程通道切片目前只订阅握手 revision 之后的事件，在本机显示事件类型并 ACK；**不传输远程聊天历史、消息或附件，不执行远程命令，也未实现断线期间历史事件补齐**。不要把 protocol/security 单测或 UI 接线描述成手机互通完成。

当前仍是**可运行的迁移阶段切片，不是完整产品，也不替代官方 Electron**。本机 Rust Host 与聊天的既有功能范围包括：官方 Host health 与 loopback token 校验、客户端启动的前台 Host 子进程启停、Bot roster/选择、历史与较早分页、文本/文件附件分块上传/发送、SSE catch-up/live/revision 重连与消息更新、发送响应状态、线程列表/创建/详情 transcript/发送及基础停止/重试、Bot 基础创建/删除/设置字段编辑；权限与 decision 有基本卡片和 Host 回应调用。验证证据区分：本轮 workspace 检查通过（31 passed、3 ignored）；本轮隔离 `nsh check`、headless/native macOS UI tests 各 4 passed；本轮 arm64 `.app` `nsh-client/.nsh/out-closeout-20261203/Codync NSH.app` 已重建，adhoc 签名结构验证通过，隔离启动存活 8 秒。Direct 与 private Relay 的隔离配对/加密 E2E 有先前运行记录，本轮未重跑；这类隔离结果不等于真实账户、iPhone 或用户 Cloud E2E，也没有人工逐屏视觉确认。

仍未完成或未验收：Bot 完整表单/模板/导入/Memory；Markdown 与所有官方聊天 entry/trace/handoff、查找/排队/粘贴/拖放/附件预览下载；完整工作线程筛选/分页/diff；Workflows canvas/editor；Routines 的完整排程；Marketplace、Library/Artifacts、Usage、Settings、SSH、Voice/Call、Screen、Tray/Island、系统通知/更新/安装卸载，以及 Windows/Linux 支持。非聊天导航部分页面仍为通用 Host 字段面板，不等于页面迁移。审批/decision UI 仍需真实审批人工验收。完整清单与阶段计划见 `../docs/nsh-migration-plan.md` 和 `../docs/nsh-migration-inventory.md`。

打包产物示例：`nsh-client/.nsh/out-closeout-20261203/Codync NSH.app`。这是未经公证、adhoc 签名的开发验证包，不是正式发布安装器；本机 Host token 目前由本地文件/进程环境读取，不是正式发布级系统安全存储。远程账户凭证由 `nshm` 账户层管理，但真实凭证流程未经本轮验收。

`nshm` 协议层具备并经隔离测试覆盖加密 Direct/Relay 配对与 RPC；NSH UI 面向账户电脑的出站通道当前使用 Relay。
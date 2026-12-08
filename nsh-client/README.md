# Codync NSH TSX 客户端

产品入口是 App.tsx，UI 运行于 NSH 0.8.0 的 QuickJS。窗口、菜单、通知、文件选择、剪贴板和语音识别由 TSX 使用官方系统 API；自定义协议、后台任务和受限原生能力放在 ext/。旧 Rust App 及其测试驱动已移除，当前目录不再是 Cargo app，不能用 cargo run 启动界面。

当前实现与验收边界以 [TSX 状态矩阵](../docs/nsh-tsx-status.md) 和 [整合记录](../docs/nsh-tsx-integration-20261207.md) 为准。旧 Rust UI 的历史测试、打包记录不验证本实现。Remote 入口保持禁用；真实 Host、账户、附件和最终打包仍有未完成验收项。

## 工具链与运行

固定 CLI 版本为 0.8.0，对应 nsh.json 中的精确版本。已有运行证据是在 macOS 断开 Host 的环境下取得的；不要更新全局 CLI 或自动连接用户 Host 来重现。

```sh
cd nsh-client
~/.local/bin/nsh --version
~/.local/bin/nsh run
```

nsh run 载入 TSX 并支持 UI 热更新。自定义模块由 nsh.json 的 dependencies 显式声明：codync-native、codync-system、codync-artifact-view 及官方 nsh-extra。根 Cargo workspace 只包含必要 native/runtime crate；生成的 .nsh/rust 是工具链输出，不能替代 TSX 入口。

## 验证与打包边界

新 TSX 结构化用例在 tests/ 中，通过 nsh test 执行；UI 变更另需真实渲染截图和模型视觉审查。旧根目录兼容测试指向 Rust App，已随旧入口清除，不能再由默认测试发现误跑。

本分支统一 nsh check、原混合测试批次及 native Remote 测试已达到各自停止条件。不要通过 cargo check、直接 TypeScript 编译、改过滤器或换入口做等价第四次验证。新功能独立用例的范围与证据需单独记录。清理不会重置预算，当前统一类型正确性仍未重新验证。

最终发布需在允许的验证路径明确后使用官方 nsh package；本轮没有新产品包，不把旧 .app 当作当前产物。隔离 Host 联调必须使用合法独立环境，不访问生产账号、Keychain、token、SSH 或服务。

## 源码保留与恢复

保留 nshm、ext/codync-native、ext/codync-system、ext/codync-artifact-view、公开 account-config.json、所有当前 TSX 测试与交付证据。源码清理清单、删除原因和 Git 恢复来源见 [清理记录](../docs/nsh-tsx-cleanup-20261207.md)。历史迁移文档继续保留作对照，不以其中旧完成标签覆盖当前矩阵。

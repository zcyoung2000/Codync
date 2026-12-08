# Memory TSX 验证材料

本轮只编写代码和用例，没有运行构建、类型检查、测试、Host 或 UI。由集成人接入公共 FeatureClient/UI 后统一执行，不能把本目录当通过证据。旧 Rust UI 编译、HostFlow、群键盘、picker/clipboard、系统抓图等冻结范围继续保持；本 fixture 不访问生产 Host、token、DB 或 Keychain。

- `model.test.ts`：官方 numeric fact/Dream id、Bot/层/文件归属、来源/额度、可选旧 Host 字段、列表 hash/版本关联、20 版本上限。
- `controller.test.ts`：真实只读请求载荷、Bot 往返和同名跨层迟到响应、memoryRev 回退、项目层重读、说明关闭、bool/null/shared、fresh 目标/目录/能力/值检查、pending 防重、成功不覆盖 Host 状态、Unknown 跨页面存留及显式确认、迟到设置回执、已知失败、异常 Unknown、页面销毁。
- `MemoryFixture.tsx`：仅本地 FeatureClient，使用真实公共 UI，提供 Bot 切换、离线、共享 Harness、Unknown、空和错状态。与页面一样全部 TSX，没有 Rust 组件包装或原生业务模块导入。
- `MemoryPage.test.tsx`：结构化页面交互草案，使用官方 `nsh/test`、稳定文本/role/testID 和至少 30 秒超时；不使用像素坐标。

统一验收还须在真实 NSH 渲染中检查：事实长文/来源、笔记正文与历史版本（含删除/空内容）、项目层、Dreams 长列表回收、共享开关 on/off、Harness bool/null/shared、错误刷新、Unknown 确认以及 Bot/Host 切换迟到结果。fixture 的列表 hash 是测试数据，仅用于关联检查，不是正文摘要计算证明。

视觉验收必须生成真实渲染截图并交模型视觉审查，至少覆盖宽/窄侧栏、明暗主题、长文和错误/Unknown/说明弹窗。检查重叠、裁切、间距、焦点和滚动；结构断言或几何数据不能代替视觉审查。此处未生成截图、未宣称视觉通过。若统一验证触及既有冻结目标，继续停止并报告，不换命令或路径绕过。

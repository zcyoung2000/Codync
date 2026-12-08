# NSH 框架与夹具静态复核，2026-12-08

本记录依据现存原始日志、本项目固定的 NSH 0.8.0 checkout、生成声明及对应源码完成。此轮没有运行编译、测试、应用、截图或真实 Host 操作；静态修正均未复验。统一 check、Remote、Connector/Webhook 和工作流画布已有停止预算均保持不变。

## 版本与测试模型

应用清单固定 `nsh: =0.8.0`。官方同版本 [Building with Rust](../.nsh/official-nsh-0.8.0/website/docs/rust.md) 明确多数 UI、状态和业务逻辑在 QuickJS/TSX；自定义平台/性能能力由应用 `ext/` 或 `nshm` 中 Rust 暴露。Rust-only UI 与“把整套 Rust App 包成 TSX 导出”都不是此项目的架构。

官方 v0.8.0 [测试文档](../.nsh/official-nsh-0.8.0/website/docs/testing-and-trace.md) 与生成的 [测试声明](../nsh-client/.nsh/types/nsh/test.d.ts) 记载：`App.scroll(selector, distance)` 的 `distance` 是点数 `number`；`App.layout` 给布局点位且不含 view transform；`App.drag` 的 `by` 也是屏幕/surface 点数；`setViewport` 会调整被测窗口/画布。macOS NSH agent 的 [窗口初始化](../.nsh/official-nsh-0.8.0/crates/nsh-platform-macos/src/window.rs) 用 Window 的 `defaultSize` 创建实际窗口，所以当入口显式声明 Window 初始尺寸时，应以随后 `setViewport` 和 `Window.state()` 为实际尺寸依据，不以 `open` 的初始 width/height 或文件名推定。Touch 的生成类型和 v0.8.0 [ResponderEvent](../.nsh/official-nsh-0.8.0/crates/nsh-core/src/element/responder.rs) 区分目标本地 `locationX/Y` 与 surface `pageX/Y`。

## 原日志分类

- **产品类型/语法缺陷**：check attempt 1 报 `codync-system` 找不到 `JsonValue`，当前 crate 源码已有显式 `nsh_core::JsonValue` 导入；attempt 2 的 Extensions TSX JSX 解析错误，已针对闭合结构静态修正；attempt 3 报告的 AlertDialog 字段、Button desktop 属性、异构 JSON 推断、线程行对象与 Remote 泛型输入诊断，其后有对应静态改动，具体未验证边界仍见 [集成记录](nsh-tsx-integration-20261207.md)。这些不是成功构建的证据。
- **当前新产品缺陷**：固定版本生成声明的 `AlertDialogOptions` 只有 `description`，无 `message`；后续加入的 Routine Webhook 确认框曾传 `message`。已在 `nsh-client/src/features/routines/RoutineWebhookPanel.tsx` 改用 `description`。没有重跑全局类型检查或 UI，所以该修复仍未验证。
- **夹具坐标缺陷**：直接拖线原生日志显示两个端口的 `app.layout` 布局位置。在官方 `Screen::layout_nodes` 中布局变换被明确忽略；生产画布节点却受相机 scale 变换。布局差可消去共同平移，但不是屏幕拖动差：夹具必须乘生产组件实际报告的相机倍率，`App.drag` 参数才与事件的 surface 位移同空间。现在的 `workflow-links/Native.test.tsx` 用 `onCameraChange` 的准确倍率做转换；它和生产页直连保存/Unknown 断言尚未复验。不能以偶然靠近端口的 100% 独立画布结果证明 44%/76% 页面拖线成功。
- **夹具参数缺陷**：原 `connector-webhook-unknown-3.log` 在交互前报告 `App.scroll.distance` 收到 object，而生成声明要求 numeric point distance。当前调用使用 `700` 数值。日志没有覆盖这之后的滚动、输入和页面状态；纠正参数不等于测试通过，原三次预算不因修正而重置。
- **窗口/截图夹具缺陷与环境边界**：原节点宽度材料显示测试虽请求窄尺寸，显式 Window `defaultSize` 仍得到 1400×900 点、2800×1800 像素。NSH macOS 测试 Resize 会把窗口夹在屏幕 `visibleFrame` 内，但这一事实并不能证明历史每个截图缺口原因。应保留实际 Window state、截图 PNG 尺寸和调用的 `setViewport` 记录。NSH 日志报告 WindowServer 图像为空时，提供的图是 NSH 进程内绘制，不是系统实拍；旧材料中隔离 HOME 缺 rustup 工具链属于环境/工具链限制，不是当前产品编译结论。

## 仍无法由静态资料判定

之后新增的 TSX 尚无一次最终完整类型检查。旧 check 报告后的静态修正、此轮 Webhook AlertDialog 属性修正、缩放拖线修正和数值滚动参数都没有重跑验证；不能判断它们是否能完整编译，也不能判断真实 Host 接受工作流保存或 Unknown 场景是否正确。仍缺合法验收条件的画布拖线/保存方向不得以另一个 filter、入口或窗口尺寸再跑。

此处没有改 `nshm/**` 或 `nsh-client/ext/codync-native/**`、正常 index、生产账户/凭据/Host、Remote 状态，也未执行统一 check、既有目标、截图或 UI 操作。后续需要协调的两种实质不同路径：其一，保持当前源码，将既有画布/统一 check 的验收阻断列入主会话，等合法的新验收条件后一次集中验证；其二，不触碰熔断运行方向，先在固定 NSH 声明与源码范围内做静态 API/类型收敛，并将所有新增诊断都标为未验证，直到协调者提供不同且有授权的验证条件。此选择不重置预算，也不代表客户端可用。

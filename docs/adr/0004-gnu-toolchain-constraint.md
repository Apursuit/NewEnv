# ADR-0004：首期使用 GNU 工具链，不使用 MSVC

- 状态：已接受（项目所有者决定）
- 日期：2026-12-11
- 决策者：项目所有者
- 相关文档：[架构总览](../02-architecture/overview.md)、[路线图](../05-roadmap.md)、[风险登记](../04-quality/risks.md)

## 背景

当前开发环境默认工具链为 `stable-x86_64-pc-windows-gnu`；项目所有者明确要求首期**不使用 MSVC**。

GPUI/GPUI Kit 在 Windows 上的既有资料与示例多基于 MSVC 环境；本地 GPUI v0.3.0 文档明确要求 MSVC C++ 工具链和 Windows SDK，并注明不覆盖 GNU 工具链。实际依赖 `gpui-pre 0.3.16` 是 `zed@344bcda` 的快照，与 v0.3.0 tag 不是同一提交。GNU 工具链下的兼容性尚未验证，可能遇到：

- 原生依赖（DirectX/DirectWrite/DirectComposition 等）链接问题；
- `windows` crate / 资源编译（manifest、rc）差异；
- 第三方构建脚本假设 MSVC；
- 打包、调试、符号处理差异。

这不是一个可以靠“改一行配置”忽略的问题，必须在 M0 用事实确认。

## 决策

1. 首期统一使用 `stable-x86_64-pc-windows-gnu`；
2. 不切换 MSVC，不把 MSVC 作为首期备选；
3. 将“GPUI + GNU 可构建、可运行、可输入中文”列为 M0 门槛（R-01）；
4. `devhub-core`、`devhub-cli`、`devhub-shim` 不依赖 MSVC 专有特性，保证即使 UI 受阻也能继续；
5. 若 M0 确认 GPUI 在 GNU 下不可用：
   - M2 暂停；
   - 项目所有者决定后续 UI 方案（等待上游修复、换 UI 框架、或首期仅 CLI）；
   - **不擅自切换 MSVC**。

## 后果

**正面**

- 遵守项目所有者约束；
- 核心/CLI 不受 UI 工具链问题影响；
- 提前暴露 GNU 兼容性问题，避免 M2 才发现。

**负面**

- GPUI UI 可能无法按计划实现；
- 部分 Windows 原生依赖可能需要额外修补；
- 打包/签名/调试体验可能与主流教程不同；
- 若最终必须换 UI，M2 需要重新评估。

## 备选方案

1. **MSVC**：项目所有者首期明确不使用，否决。
2. **换 UI 框架**：作为 M0 失败后的备选，不在首期主动切换。
3. **首期只做 CLI**：作为降级路径，保留 core 价值。

## 验证方式

M0 必须记录：

- `cargo build` / `cargo run` / `cargo build --release` 的完整结果；
- Windows SDK / `fxc.exe` 是否可用（GPUI release 构建需要），以及 MinGW `windres` 是否可用；
- 窗口是否正常、中文输入是否可用、DPI 是否正常；
- 失败时的完整错误与最小复现；
- 结论写入 [notes/m0-findings.md](../notes/m0-findings.md)。

## 备注

本文档不评价 MSVC 与 GNU 的优劣，只记录项目约束和验证要求。其他文档不得把 MSVC 写成首期方案或默认前提。

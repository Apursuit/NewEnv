# ADR-0001：核心逻辑与 UI 分离，CLI 先行

- 状态：已接受（项目所有者决定）
- 日期：2026-12-11
- 决策者：项目所有者
- 相关文档：[架构总览](../02-architecture/overview.md)、[项目结构](../02-architecture/project-structure.md)、[路线图](../05-roadmap.md)

## 背景

首期使用 GPUI + GPUI Kit 构建桌面界面。GPUI Kit 0.13.0 锁定上游 `gpui-pre 0.3.16` 快照，GPUI Kit 本身仍在快速迭代；同时项目约束使用 GNU 工具链，Windows 下 GPUI 的兼容性尚未验证（见 ADR-0004）。

如果核心下载、校验、解压、安装、shim 逻辑直接写在 UI 事件里，会产生三个问题：

1. 无法在无界面环境下验证安装闭环；
2. GPUI 编译/API 问题会阻塞所有功能开发；
3. 将来更换 UI 框架需要重写业务逻辑。

## 决策

采用 workspace 分层：

```text
newenv-core   领域逻辑，不依赖 GPUI
newenv-cli    无界面验证工具
newenv-shim   独立转发程序
newenv-app    GPUI 桌面应用，只依赖 core 的公开接口
```

- 先在 M1 用 CLI 完成安装/切换/卸载闭环；
- M2 再做 GPUI 界面；
- core 通过异步命令 + 事件流与 UI 通信；
- UI 不做业务文件 IO、网络、PATH 修改或状态读写；允许使用系统目录选择器、打开目录/日志、剪贴板等平台 UI 能力。

## 后果

**正面**

- 安装逻辑可在 CLI/集成测试中验证；
- GPUI 风险被隔离在 UI 层；
- 将来换 UI 框架或增加 Web/CLI 形态成本低；
- CLI 本身可作为诊断工具。

**负面**

- 多一个 crate 边界和接口设计成本；
- core 事件模型需要提前设计，避免 UI 反复改；
- 初期代码量比“单 crate 直接写”多。

## 备选方案

1. **单 crate，UI 直接调用业务函数**：实现快，但测试和替换 UI 困难，否决。
2. **核心与 UI 分仓库**：隔离更彻底，但首期增加版本管理成本，否决。
3. **先做 UI，再抽核心**：容易把逻辑写进 UI，返工大，否决。

## 验证方式

- M1 的 CLI 能在干净 Windows 上完成全流程；
- M2 的 UI 与 CLI 行为一致；
- core 的依赖树中不出现 GPUI/窗口相关 crate。

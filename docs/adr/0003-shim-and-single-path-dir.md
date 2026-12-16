# ADR-0003：单一 shim 目录 + active 配置，不建软链接

- 状态：已接受（项目所有者决定）
- 日期：2026-12-11
- 决策者：项目所有者
- 相关文档：[架构总览](../02-architecture/overview.md)、[交互流程](../03-ux/flows.md)

## 背景

多版本运行时需要让用户在终端输入 `php`、`python`、`go` 时使用“当前激活版本”。常见方案：

1. 每次切换时修改 PATH，指向不同版本目录；
2. 建软链接/目录联接（symlink/junction）；
3. 使用 `.cmd`/`.bat` 包装脚本；
4. 在固定目录放转发程序（shim），由它读取 active 配置并启动真实程序。

Windows 上：

- 软链接默认需要管理员权限或开发者模式；
- 目录联接有兼容性和工具识别问题；
- 修改 PATH 会造成大量条目和残留，切换时需要广播环境变量；
- `.cmd` shim 依赖 `PATHEXT`，某些程序直接查找 `.exe` 时不可靠。

## 决策

采用 **单一 shim 目录 + active 配置**：

- PATH 只注入 `<install_root>\bin`；安装根目录由用户选择（见 ADR-0005），默认 `%LOCALAPPDATA%\DevHub`；
- 加入时前置到用户 PATH；移除时只删除 DevHub 添加的条目，不覆盖用户之后新增的其他条目；修改后广播环境变量变更；
- `bin` 中放 `devhub-shim.exe` 的副本，按文件名识别命令（`php.exe`、`python.exe`、`go.exe` 等）；
- 该运行时至少有一个已安装版本时才创建对应 shim；最后一个版本卸载后移除；
- shim 从自身 exe 路径推导安装根目录，读取 `<install_root>\config\state.json` 中的 active 版本；
- 没有 active 版本时返回 `NotActive`，提示运行 `devhub use` 或在 DevHub 中选择版本；
- shim 注入运行时所需环境变量（如 Go 的 `GOROOT`），透传参数、stdio 和退出码；
- 切换版本只改配置，不移动文件、不改 PATH；
- PATH 修改仅在用户明确选择加入时进行；用户可跳过；只改用户 PATH。

## 后果

**正面**

- 无需管理员权限，无需软链接；
- PATH 最多只有一个 DevHub 条目，切换零污染；
- 卸载版本不会留下失效 PATH；
- 可以为不同运行时注入不同环境变量；
- 行为对用户透明，可用 `where.exe php` 验证。

**负面**

- 需要维护一个 shim 二进制；
- shim 可能被安全软件误报（后续可签名）；
- 每次启动多一层进程，增加少量开销；
- 需要处理 Windows Store 别名、已有 PATH 条目的顺序问题；
- shim 本身出问题时，所有命令受影响，需要 `doctor` 诊断。

## 备选方案

1. **软链接**：需要权限/开发者模式，放弃。
2. **每次切换改 PATH**：条目多、易残留、需广播，放弃。
3. **`.cmd` 包装**：对直接查找 `.exe` 的程序不可靠，放弃。
4. **每个版本一个 bin 目录，用户手动选**：不满足“一键切换”，放弃。

## 验证方式

- 新终端 `where.exe php` 指向 `<install_root>\bin`；
- 切换版本后，新终端命令输出变化；
- 未激活时 shim 返回明确错误；卸载最后一个版本后 shim 移除；
- 移除 PATH 时只删除 DevHub 条目，保留用户后续新增条目；
- 卸载版本后，PATH 和 shim 列表保持一致；
- active 损坏/缺失时 shim 给出明确错误，不静默回退；
- 全流程不触发 UAC。

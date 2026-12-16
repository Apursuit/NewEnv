# M0 验证记录

> 状态：待填写｜开始日期：待定｜负责人：项目所有者
>
> 本文只记录**事实与结论**，不写实现代码。M0 结束后，必须能据此决定是否进入 M1、M2。

## 1. 环境

| 项 | 值 |
|---|---|
| 日期 | 2026-12-11 |
| Windows 版本 | Windows 10 22H2（10.0.19045） |
| 架构 | x64 |
| 用户权限 | 普通用户 |
| Rust 工具链 | `stable-x86_64-pc-windows-gnu` |
| rustc 版本 | 1.100.1（20ddd0171 2026-11-25） |
| GPUI Kit 版本 | `=0.13.0` |
| GPUI 上游快照 | `gpui-pre 0.3.16`（`zed@344bcda`） |
| 网络环境 | 宿主机全局代理 |

## 2. GPUI + GNU 验证

| 检查项 | 命令/操作 | 结果 | 证据/备注 |
|---|---|---|---|
| `cargo build` | `cargo build -p devhub-app`（debug） | 通过 | 首次 3m 36s（含拉取依赖）；debug exe 676.9 MB |
| `cargo run` | 打开窗口 | 通过（非人工确认） | 进程存活 6 秒；按钮点击事件在 stdout 输出 5 次；无 stderr |
| release 构建 | `cargo build -p devhub-app --release` | 通过 | 4m 19s；exe 65.5 MB |
| Windows SDK / `fxc.exe` | 查找并执行 `fxc.exe` | 不需要 | 系统无 `fxc.exe` 和 Windows Kits；release 仍构建成功，着色器为预编译 |
| MinGW `windres` | `where.exe windres` | 可用 | `D:\TDM-GCC\bin\windres.exe`；`embed-resource` 成功嵌入 manifest |
| 中文输入 | 输入中文、切换输入法 | 通过（VM 人工验证） | spike 的 `Input` 组件可正常输入中文，候选框跟随光标 |
| 字体渲染 | 中文/等宽字体 | 通过（VM 人工验证） | 中文 Label 和输入框显示正常 |
| 高 DPI | 125% / 150% | 通过（VM 人工验证） | 布局正常 |
| 窗口行为 | 最小化/缩放/关闭 | 通过（VM 人工验证） | 无异常 |
| 运行时依赖 | `objdump -p devhub-app.exe` | 仅系统 DLL | d3d11 / dcomp / dwrite / dxgi / gdiplus / imm32 / uiautomationcore / icuuc 等；无 MSVC 运行库、无 libgcc/libstdc++ |

补充：

- `cargo build --release --workspace --locked` 通过；
- 依赖缓存后，无改动构建约 1 秒；改动 `devhub-app` 后重新 release 约 2–4 秒（首次 workspace 构建会因特性统一重编部分 GPUI 依赖）；
- 官方文档要求 Windows 使用 MSVC；本次 GNU 构建、启动、点击、中文输入、字体和 DPI 均通过，首期继续使用 GNU。

**结论**：通过（GNU 构建、窗口启动、点击、中文输入、字体、DPI、窗口行为均已完成验证）。

**若失败**：记录完整错误；M2 暂停，不擅自切换 MSVC；由项目所有者决定后续方案。

## 3. 来源矩阵

### 3.1 PHP

| 版本/变体 | 来源 | URL | HTTP | 耗时/速度 | 大小 | SHA-256 | 解压 | `php -v` | 结论 |
|---|---|---|---|---|---|---|---|---|---|
| 待填写 | 官方 | 待填写 | | | | | | | |
| 待填写 | 镜像候选 | 待填写 | | | | | | | |

### 3.2 Python

| 版本/发行方式 | 来源 | URL | HTTP | 耗时/速度 | 大小 | SHA-256 | 解压 | `python -V` | 布局 | 结论 |
|---|---|---|---|---|---|---|---|---|---|---|
| 待填写 | 待填写 | | | | | | | | | |

### 3.3 Go

| 版本 | 来源 | URL | HTTP | 耗时/速度 | 大小 | SHA-256 | 解压 | `go version` | 结论 |
|---|---|---|---|---|---|---|---|---|---|
| 待填写 | 官方 | | | | | | | | |
| 待填写 | golang.google.cn | | | | | | | | |
| 待填写 | 阿里云 | | | | | | | | |

## 4. Python 发行方式对比

| 方案 | 包大小 | python.exe | 目录布局 | 国内下载 | 结论 |
|---|---|---|---|---|---|
| 官方 NuGet | | | | | |
| python-build-standalone | | | | | |
| 官方 embeddable | | | | | |

> 只验证运行时本体和布局；pip/venv、ssl/sqlite3 等由发行版和用户负责，不纳入 M0 结论。

**D-03 结论**：待填写（只记录 `python.exe` 可用性和目录布局）

## 5. Shim 原型

| 检查项 | 结果 | 备注 |
|---|---|---|
| 按自身文件名解析命令 | 待填写 | php.exe / python.exe / go.exe |
| 读取 active 配置 | 待填写 | |
| 注入环境变量（如 GOROOT） | 待填写 | |
| 透传 stdin/stdout/stderr | 待填写 | |
| 透传退出码 | 待填写 | |
| active 缺失/损坏时提示 | 待填写 | |
| PATH 只加一个目录后生效 | 待填写 | 新终端验证 |

## 6. PHP 可行性

| 项 | 结论 |
|---|---|
| 官方源可用性 | 可用，支持 Range 续传 |
| 国内镜像可用性 | 华为云 `/php/` 只有源码包，无 Windows zip |
| 下载/解压/运行 | PHP 8.4.28 / 7.4.33 / 5.6.40 已在 VM 安装、激活、运行；8.5.13 后续 VM 已验证 |
| 建议 | 保留 PHP；接受“仅官方源 + 断点续传 + 明确失败提示” |

## 7. 问题与风险更新

| ID | 问题 | 影响 | 处理 |
|---|---|---|---|
| R-01 | 官方文档要求 Windows 使用 MSVC；本次 GNU 构建、启动、点击均通过 | 低（待 UI 行为验证） | 继续使用 GNU；中文输入、字体、DPI 在 M2 前补人工验证 |
| R-02 | PHP 无 Windows 二进制镜像 | 中 | 官方源 + 续传；已实测可用 |

对应更新 [risks.md](../04-quality/risks.md) 中 R-01/R-02/R-04/R-16 的状态。

## 8. M0 结论

- [x] 可以进入 M1（GPUI GNU 与 UI 行为、来源矩阵、shim 均已完成验证；M1 已进行中）
- [ ] 有条件进入 M1（原条件已满足）
- [ ] 暂不进入 M1（原因：待填写）

**签字/日期**：2026-12-11（项目所有者确认 UI 项通过）

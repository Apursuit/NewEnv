# ADR-0006：安装器选择单目录，GUI 首次启动自动初始化

- 状态：已接受（项目所有者决定）
- 日期：2026-12-19
- 决策者：项目所有者
- 相关文档：[ADR-0005](0005-per-user-install-root.md)、[架构总览](../02-architecture/overview.md)、[首期范围](../01-product/scope.md)、[交互流程](../03-ux/flows.md)

## 背景

首期需要提供可分发的 Windows 安装包。此前设想由首次启动或 `devhub init` 选择安装根目录，并把 `bootstrap.json` 固定放在 `%LOCALAPPDATA%\DevHub`。这样程序目录和开发环境目录会分开，升级和卸载时容易遗漏；用户也明确要求第一版保持单目录和干净卸载。

## 决策

### 安装

- 使用 Inno Setup 6 制作 `DevHub_x64_setup.exe`，`PrivilegesRequired=lowest`，不触发 UAC。
- 默认安装目录为 `%LOCALAPPDATA%\DevHub`，安装器允许用户改到其他本地固定磁盘目录；安装器负责目录校验（绝对路径、固定磁盘、非盘符根、非受保护目录、当前用户可写、非空目录须为空或已有 DevHub 目录）。目录不存在时允许由安装器自动创建：先临时创建目标目录并验证可写，再清理临时目录，由安装器正式创建；不因父目录不允许直接写文件而误判（例如标准用户在 `C:\` 根目录可创建文件夹但不可创建文件）。
- **程序目录与开发环境目录合并为同一个目录**，其中同时存放 `devhub-app.exe`、`devhub.exe`、`bin`、`versions`、`cache`、`config`、`logs`、`data` 和 `bootstrap.json`。
- 安装包只包含 `devhub-app.exe` 和 `devhub.exe`；`devhub-shim.exe` 仍不分发，实际 shim 是 CLI 的硬链接或副本。
- 安装器默认勾选“加入用户 PATH”和“创建桌面快捷方式”，用户可手动取消；开始菜单快捷方式默认创建。
- 安装器不写 `bootstrap.json`、不初始化环境目录。当用户勾选加入 PATH 时，安装器在安装目录写入临时标记 `installer-init.ini`（`path=add`）。

### 首次启动

- 打开 GUI 时若程序目录没有 `bootstrap.json`，自动以 EXE 所在目录为安装根目录完成初始化：创建目录布局、写入 `<install_root>\bootstrap.json`、生成 `config/state.json`、把同目录的 `devhub.exe` 复制到 `<install_root>\bin\devhub.exe`。初始化在后台线程执行，窗口立即显示“正在初始化 DevHub”页面并保持响应，完成后切换到主界面。
- 若存在 `installer-init.ini`，自动初始化按其中记录的 PATH 选择加入或跳过用户 PATH，成功后删除标记。
- `bootstrap.json` 放在自定义安装目录下，不再固定在 `%LOCALAPPDATA%\DevHub`。`<install_root>\bin\devhub.exe` 从上一级目录定位 `bootstrap.json`。
- 首启不显示目录/PATH 向导；初始化失败时显示错误页并提示检查安装目录。

### 卸载

- 首版卸载以“干净清除自身”为目标：在删除数据前调用 `devhub.exe uninstall-cleanup`，移除 DevHub 添加的 PATH 条目，并按 `state.json` 的 `envOwnership` 记录恢复仍由 DevHub 管理的 `JAVA_HOME` 等用户级变量；用户外部修改过的值保持不动。
- 随后删除安装目录内全部内容（程序、下载的运行时、数据库数据、配置、日志、缓存、`bootstrap.json`、主题设置等）、快捷方式和卸载登记。
- 卸载前需要提示数据将被删除。首版不提供“保留数据卸载”或“清空全部数据”选项。
- 升级和更细的卸载边界暂不展开，后续版本再讨论。

## 影响

- ADR-0005 中“首次启动选择目录”“固定指针 `%LOCALAPPDATA%\DevHub\bootstrap.json`”和“首期不迁移目录”的规则由本 ADR 修订；自定义位置的选择点改为安装器。
- 安装版统一以程序目录作为安装根目录；`devhub init` 用于源码/CLI 场景，默认初始化当前程序所在目录。
- 应用图标、EXE 文件属性和版本信息统一后续再处理。
- 卸载会删除开发环境数据，文档和卸载提示必须明确告知。


## 安装器保护补充

- 安装前调用打包的 CLI 检查安装目录下的进程，存在运行时或 GUI 时要求先正常退出，再重试，不强制关闭。
- 卸载显示一次数据库数据删除确认，静默卸载拒绝执行。清理程序缺失、进程仍运行、状态文件损坏或环境清理失败均取消卸载。
- 升级保留原 PATH 选择，GUI 启动时更新 bin 中的 CLI 及已启用运行时的 shim。
- 安装 LICENSE、THIRD-PARTY-NOTICES.txt 和 licenses，关于页提供读取入口。

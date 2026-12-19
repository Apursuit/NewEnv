# 源码导航与调优

先从用户动作定位入口，再沿调用链查找耗时或状态变化。[架构总览](overview.md)列出磁盘文件和写入边界。

## 按现象定位

| 现象 | 代码入口 | 首先确认 |
| --- | --- | --- |
| 页面打开慢、切换卡顿 | [app.rs](../../crates/devhub-app/src/app.rs) 的 `load_data`、`refresh`、`render` | 分开记录状态读取、视图构建、后台回调耗时。检查渲染期间是否反复读盘 |
| 空闲 CPU 偏高 | [metrics.rs](../../crates/devhub-app/src/metrics.rs)、[app.rs](../../crates/devhub-app/src/app.rs) | 区分整机和进程指标。比较概览、其他页面与服务停止后的进程 CPU，查看定时器是否触发多余刷新 |
| 下载开始慢或中途变慢 | [source.rs](../../crates/devhub-core/src/source.rs) → [install.rs](../../crates/devhub-core/src/install.rs) | 分开计时探测、首字节、传输、校验、解压。对照相同文件和缓存状态，记录来源主机 |
| 暂停任务恢复异常 | [install_task.rs](../../crates/devhub-app/src/install_task.rs) → [downloads.rs](../../crates/devhub-core/src/downloads.rs) | 对比任务历史、磁盘上的 `.part` 和待清理记录。查看服务器是否接受 Range |
| 启用后终端仍是旧版 | [shim.rs](../../crates/devhub-core/src/shim.rs) → [capabilities.rs](../../crates/devhub-core/src/capabilities.rs) → [apply.rs](../../crates/devhub-core/src/apply.rs) | 先查实际命令路径，再看 active、共享命令归属和 PATH 顺序 |
| 并发安装后记录丢失 | [state_writer.rs](../../crates/devhub-core/src/state_writer.rs) → [state.rs](../../crates/devhub-core/src/state.rs) | 区分写入丢失和页面快照过期。检查是否有绕过 writer 的写入 |
| 数据库启动慢、账号不对 | [共用进程和配置](../../crates/devhub-core/src/mariadb_runtime.rs) → [MySQL 初始化与客户端](../../crates/devhub-core/src/mysql_runtime.rs) | 区分初始化、进程启动、端口监听及身份验证。核对引擎、完整版本、端口与配置路径 |
| 网站启停异常 | [Nginx 配置](../../crates/devhub-core/src/sites.rs) · [进程托管](../../crates/devhub-core/src/site_runtime.rs) · [Caddy](../../crates/devhub-core/src/caddy_sites.rs) · [Tomcat](../../crates/devhub-core/src/tomcat_runtime.rs) | 区分配置校验、端口占用、进程退出和就绪超时 |
| 页面显示与操作不一致 | [运行时视图](../../crates/devhub-app/src/views/runtimes.rs) → [应用事件](../../crates/devhub-app/src/app.rs) | 核对当前页面、引擎、任务状态与回调目标。MySQL 和 MariaDB 共用视图 |
| 首次启动未初始化或初始化失败 | [config.rs](../../crates/devhub-core/src/config.rs) 的 `executable_root`、`installer_path_mode` → [app.rs](../../crates/devhub-app/src/app.rs) 的 `ensure_initialized` | 检查 `bootstrap.json` 是否位于程序目录、`installer-init.ini` 是否存在、目录是否可写 |
| 打包安装流程 | [DevHub.iss](../../installer/DevHub.iss) · [package.ps1](../../scripts/package.ps1) | 核对两个 EXE 是否已构建、安装任务默认值、卸载清理顺序和输出 `dist/DevHub_x64_setup.exe` |

## 新增或修改运行时

1. 只改已有发行包版本，先检查[内置清单](../../assets/manifests/manifest.json)和[清单规则](manifest.md)。如果包内布局、命令或版本格式变化，再调整适配器。
2. 新增运行时，从 [manifest.rs](../../crates/devhub-core/src/manifest.rs)、[install.rs](../../crates/devhub-core/src/install.rs) 和 [capabilities.rs](../../crates/devhub-core/src/capabilities.rs) 接入。核对安装校验、命令冲突和卸载影响。
3. 同步 [CLI 分发](../../crates/devhub-cli/src/main.rs)、[UI 任务](../../crates/devhub-app/src/install_task.rs)、[导航](../../crates/devhub-app/src/views/runtimes.rs) 和[图标资源](../../crates/devhub-app/src/main.rs)。新增服务还需处理退出和版本保护。
4. 按[测试矩阵](../04-quality/test-matrix.md)选择受影响用例，记录通过的具体版本。

## 调优记录建议

同一台 VM、同一 release 构建方式，固定运行时版本、数据量和操作步骤。冷启动和热启动分开比较，每次只改一个因素。

| 场景与条件 | 改前 | 改后 | 结果与副作用 |
| --- | --- | --- | --- |
| 例：空闲数据库页，服务已停止，观察 60 秒 | 进程 CPU、工作集、刷新次数 | 同口径记录 | 切换和启停后状态是否仍及时更新 |

概览中的 CPU 和内存状态是整机指标，应用内存是进程工作集。报告进程 CPU 时请单独采集。排障日志不要附带数据库密码。

# DevHub

Windows 本地开发环境管理器：用绿色压缩包管理常见开发运行时的多版本安装、切换与卸载。

> 当前阶段：M1 已完成，M2 进行中（M2-04 VM 已验证；概览、日志页、设置页、下载管理页已实现；PHP/Python/Go/Java/Nginx/MariaDB/PostgreSQL/SQLite/Node.js/MySQL/Caddy/Tomcat 等运行时已接入，Tomcat 运行层阶段 A 已通过 VM 验证；Nginx 站点配置阶段 A 已完成；Nginx 站点运行层阶段 B 首版已通过 VM 验证；Caddy 运行层阶段 A（静态站点）已实现，CLI `devhub caddy-site` 管理站点，GUI 只读展示；数据库服务运行层待做）。PHP 覆盖 8.6.0 / 8.5.13 / 8.4.28 及 8.3–7.0、5.6/5.5 的 legacy 最终版（共 14 个），Python 覆盖 2.7.18 与 3.5.4–3.15.3，Go 覆盖 1.20.14–1.27.5，Java 覆盖 8u482–8u514、11/17/21/25 LTS、26/27，Node.js 覆盖 14.21.3–26.15.0；下载支持多源测速选源、断点续传、峰值/用时、任务历史与 `.part` 清理，全部已收录运行时版本均已通过 VM 验证。
>
> 当前范围以 [PROJECT.md](PROJECT.md) 为准；本文中的“愿景”不等于首期承诺。

## 为什么做 DevHub

Windows 上安装和切换开发运行时，常见几类麻烦：

- 官方安装包会写注册表、装服务、改系统 PATH，卸载不干净；
- 多版本共存依赖手工解压、改环境变量或软链接；
- 国内网络访问部分官方下载源不稳定；
- 集成环境（如 Laragon、PhpStudy）偏重，不适合只想管理几个 CLI 运行时的开发者。

DevHub 的目标是把这件事做成：**绿色、可验证、可回退、无需管理员权限**。

## 首期范围（Phase 1）

- 运行时：PHP、Python（2.7.18 NuGet + 3.5.4–3.15.3 embeddable，x64）、Go（1.27.5 / 1.26.12 / 1.25.14 / 1.25.9 / 1.24.13 / 1.23.12 / 1.22.12 / 1.21.13 / 1.20.14，x64）、Java（Temurin JDK 11 / 17 / 21 / 25 LTS + 27 / 26 + 8u514 / 8u512 / 8u504 / 8u502 / 8u492 / 8u482，x64）、Nginx（mainline 1.31.11、stable 1.30.9、legacy 1.28.3–1.0.15，共 17 个版本，x64）、Apache Tomcat（5.5.36–11.0.30，共 15 个版本，x64）、Caddy（2.11.9、2.11.8、2.11.7、2.11.4，x64）、MariaDB（12.3.4、11.8.10、11.4.14、10.11.20、10.6.28，x64）、PostgreSQL（17.10、17.9、17.8、16.11、15.15，x64）、SQLite（3.55.0、3.54.1、3.53.4、3.52.0、3.51.3、3.50.4、3.44.2，x64）、Node.js（26.15.0、24.24.0、22.24.0、20.20.2、18.20.8、16.20.2、14.21.3，x64）、MySQL（8.4.13.1 与 5.5–8.0 共 10 个版本）、LLVM MinGW（20261202 等 6 个 UCRT x64 版本）
- 能力：版本浏览、下载、安装、删除、全局启用；安装后为“已安装未激活”，需显式“启用此版本”；安装位置首启或 `devhub init` 由用户选择；Nginx 站点配置（阶段 A）支持站点 CRUD、启用清单、配置生成/校验/回滚；Nginx 站点运行层（阶段 B 首版）统一使用全局启用的单个 Nginx 版本，网站 → Nginx 顶部下拉直接选择已安装 Nginx 版本，顶部统一显示运行状态与启动/重启/停止，站点行只保留编辑、启用/禁用/删除，切换版本时校验并事务切换、失败回滚，每站点独立 php-cgi；Tomcat 运行层（阶段 A 首版，VM 已验证通过）支持全局单版本、顶部下拉选择已安装 Tomcat 与 Java 版本（Java 跟随全局）、兼容性检查、启动/重启/停止、只读端口检测与打开 webapps/conf/logs，网站 → Tomcat 不再显示版本文列表；不显示 PID；深色主题下下拉菜单与背景保持清晰对比；退出时若 Nginx/Tomcat 正在运行会弹窗确认并随退出关闭服务（不做托盘化/后台继续运行）；站点列表采用两行布局（状态小方块、名称省略、固定地址列、PHP/静态站点徽标、路径省略与 tooltip）；所有页面统一弹窗交互（遮罩/浮起对话框/内部滚动/Esc 与 Enter）；概览/日志/设置/下载管理已完成可用性打磨
- 来源：官方源 + 国内镜像（含 TUNA / USTC / BFSU / NJU / 腾讯云 / 华为云 / 阿里云 / npmmirror / NuGet 国内），并行测速后选源，失败自动回退并断点续传
- 形态：Windows 10/11 x64 桌面应用 + 内部 CLI
- 权限：普通用户，无需 UAC
- 隔离：PATH 只在用户同意时注入一个 shim 目录，不建软链接；Java 额外接管用户级 `JAVA_HOME`（先备份旧值）
- 边界：只提供运行时本体；pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle 等由用户自行管理

当前**不做**：项目级环境切换、数据库初始化/服务管理、Caddy 运行层、hosts 自动写入、站点高级配置（伪静态模板、HTTPS、站点级 php.ini）、Tomcat `server.xml` 修改/端口编辑/应用部署，以及 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle、cmake 等包管理器或生态工具。Nginx/php-cgi 站点运行层与 Tomcat 运行层（阶段 A 首版）已实现，其中 Tomcat 已通过 VM 验证；完整边界见 [docs/01-product/scope.md](docs/01-product/scope.md)。

## 设计原则

1. **绿色优先**：运行时解压到用户目录，不把运行时和 DevHub 配置写注册表（用户 PATH、`JAVA_HOME` 的修改除外），不装服务。
2. **清单驱动**：版本、下载地址、校验值由 DevHub 内部维护的 manifest 描述，UI 不实时爬官网；用户不需要提供或编辑 manifest 或 adapter。
3. **单一入口**：PATH 只加用户选定安装根目录下的 `bin`（默认 `%LOCALAPPDATA%\DevHub\bin`），前置到用户 PATH；恢复时只移除 DevHub 条目，由 shim 转发到当前激活版本。Java 的 `JAVA_HOME` 指向 JDK 根目录，不把 JDK `bin` 加入 PATH。
4. **可验证**：下载必须校验 SHA-256；安装记录可审计；失败可重试、可恢复。
5. **UI 可替换**：核心逻辑与 GPUI 解耦，CLI 先验证闭环。
6. **不做隐式修改**：改 PATH、启用版本等操作必须明确告知并可撤销；已有非 DevHub 的 `JAVA_HOME` 会先备份，CLI 提示接管，UI 不额外提示，当前值可在关于页查看。
7. **下载与启用分离**：下载只完成下载、解压和记录，用户显式“启用此版本”后才切换 active；未启用时 shim 给出明确提示。
8. **运行时边界**：只管理运行时本体，不接管 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle 等包管理器或生态工具。

## 技术栈与约束

- Rust（edition 2024）
- GPUI + GPUI Kit（首期锁定 `gpui-kit = "=0.13.0"`，其上游快照为 `gpui-pre 0.3.16`；里程碑内不升级）
- Tokio、Reqwest、Serde
- Windows 10 22H2+ / Windows 11，x64
- 开发工具链：`stable-x86_64-pc-windows-gnu`（项目决定，首期不使用 MSVC）
- 本地构建：仓库内 `.cargo/config.toml` 限制 `jobs = 2`，避免编译时占满 CPU；需要更快可临时执行 `cargo build -j 8`
- GPUI 已在 GNU 工具链下完成 `devhub-app` 最小窗口 spike：debug/release 构建、窗口启动和点击通过；中文输入、字体和 DPI 仍属 M0 待人工验证项，见 [m0-findings.md](docs/notes/m0-findings.md)

## 文档

从 [docs/00-index.md](docs/00-index.md) 开始。当前文档均为草案，等待项目所有者评审。

- [PROJECT.md](PROJECT.md)：当前里程碑的唯一事实来源
- [docs/01-product/vision.md](docs/01-product/vision.md)：长期愿景（非首期承诺）
- [docs/01-product/scope.md](docs/01-product/scope.md)：首期范围与验收标准
- [docs/02-architecture/overview.md](docs/02-architecture/overview.md)：架构总览
- [docs/02-architecture/project-structure.md](docs/02-architecture/project-structure.md)：workspace 与代码结构规划
- [docs/reference/README.md](docs/reference/README.md)：GPUI / GPUI Kit 本地文档说明
- [docs/05-roadmap.md](docs/05-roadmap.md)：M0-M3 路线图

## 状态

- [x] 愿景与首期范围梳理
- [x] 文档体系与架构草案
- [x] M1 最小 CLI 骨架（init/config/list/doctor）
- [x] PHP 最小安装闭环（下载/校验/解压/激活/shim，VM 已验证）
- [x] PHP 卸载（VM 已验证）
- [x] 第二个 PHP 版本（VM 已验证）
- [x] PATH 加入/移除（VM 已验证）
- [x] PHP 7.4.33 legacy（VM 已验证）
- [x] PHP 5.6.40 legacy（安装 VC11 后 VM 已验证）
- [x] Python 3.10.11 legacy embeddable 安装/激活（VM 已验证）
- [x] Python 3.11.9 / 3.13.17 / 3.14.11 安装、切换、卸载（VM 已验证）
- [x] Python 3.12.10（VM 已验证）
- [x] Python 3.15.3 与 legacy 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4 embeddable 安装、切换、卸载（VM 已验证通过）
- [x] Python 2.7.18（官方 NuGet `python2`，需 VC++ 2008 x64 运行库 MSVCR90.dll）安装、切换、卸载（VM 已验证通过）
- [x] PHP 8.5.13（VM 已验证）
- [x] PHP legacy 版本扩充：8.3.37 / 8.2.36 / 8.1.34 / 8.0.30 / 7.3.33 / 7.2.34 / 7.1.33 / 7.0.33 / 5.5.38（VM 已验证）
- [x] PHP 8.6.0 manifest 收录（VM 已验证）
- [x] Python 卸载（VM 已验证，非活动版本）
- [x] Go 1.27.5 / 1.26.12 / 1.25.9 legacy 安装、切换、卸载（VM 已验证）
- [x] Go 1.25.14 / 1.24.13 / 1.23.12 / 1.22.12 / 1.21.13 / 1.20.14 legacy 安装、切换、卸载（VM 已验证通过）
- [x] Java 11.0.33.1+1 Temurin x64 安装、`JAVA_HOME` 接管与恢复、shim（VM 已验证）
- [x] Java 17.0.21.1+2 / 21.0.13.1+2 Temurin x64 安装、切换、卸载（VM 已验证）
- [x] Java 25.0.5.1+2 Temurin x64 安装、切换、卸载（VM 已验证）
- [x] Java 8u514-b01 Temurin x64 安装、切换、卸载（VM 已验证）
- [x] Java 8u512-b09 / 8u504-b01 Temurin x64 安装、切换、卸载（VM 已验证）
- [x] Java 27.0.1.1+4 / 26.0.2.1+1 Temurin x64 安装、切换、卸载（VM 已验证通过）
- [x] Java 8u502-b07 / 8u492-b09 / 8u482-b08 Temurin x64 安装、切换、卸载（VM 已验证通过）
- [x] Nginx 17 个版本（mainline 1.31.11、stable 1.30.9、legacy 1.28.3–1.0.15）安装、切换、卸载（CLI 与 UI，VM 已验证；运行时只管理文件，不管理启停）
- [x] Nginx 站点配置（阶段 A）：站点 CRUD、启用清单、配置生成/校验/回滚、根目录打开（VM 已验证；不启停 Nginx/php-cgi）
- [x] Nginx 站点运行层（阶段 B 首版）：全局单 Nginx 版本、顶部统一运行状态与启动/重启/停止、站点只保留编辑/启用禁用/删除、切换版本事务回滚、每站点独立 php-cgi、Job Object 生命周期、失败回滚（VM 已验证通过）
- [x] Tomcat 运行层（阶段 A 首版）：全局单 Tomcat 版本、顶部下拉选择 Tomcat/Java 版本、跟随全局 Java 兼容性检查、启动/重启/停止、只读端口检测、打开 webapps/conf/logs、Job Object（VM 已验证通过）
- [x] MariaDB 5 个版本（12.3.4、11.8.10、11.4.14、10.11.20、10.6.28）安装、切换、卸载（CLI 与 UI，VM 已验证；不初始化数据目录、不管理服务）
- [x] PostgreSQL 5 个版本（17.10、17.9、17.8、16.11、15.15）安装、切换、卸载（CLI 与 UI，17.10 VM 已验证；单源 EDB，不 initdb、不管理服务）
- [x] Node.js 3 个 LTS（26.15.0、24.24.0、22.24.0）安装、切换、卸载（CLI 与 UI，三个版本 VM 已验证；shim `node`/`npm`/`npx`，不 shim corepack）
- [x] Node.js legacy（20.20.2、18.20.8、16.20.2、14.21.3）安装、切换、卸载（VM 已验证通过）
- [x] MySQL 8.4.13.1 与 5.5–8.0 共 10 个版本；SHA-256 校验；国内源自动测速（阿里云/华为云/搜狐）与官方回退
- [x] LLVM MinGW 6 个 UCRT x64 版本；九个 shim（clang/gcc 等 + mingw32-make）；工具链自包含无需环境变量；激活时把运行时 DLL 投放进 `bin`，编译产物免配置即可运行；下载走 gh-proxy 代理加速（182 MB 约 85 秒），校验以官方 digest 为准；VM 编译验证通过
- [x] 可续传下载记录：启动扫描 `cache/downloads/*.part` 生成快照，下载管理页展示未完成的可续传条目（仅 `.part` 派生快照；任务历史另存 `config/download-history.json`）
- [x] 启用与停用分离：`devhub unuse <runtime>` 或 UI 点击对勾停用；shim 保留并提示未激活；llvm-mingw 停用时清除运行时 DLL
- [x] Caddy 运行层阶段 A（静态站点）：`devhub caddy-site list/add/edit/remove/enable/disable/start/reload/stop/status`；Caddyfile 生成与 `caddy validate` 前置校验、失败回滚、任意端口占用检测、reload 热应用；GUI「网站 → Caddy」只读站点列表与状态按钮；不含 PHP/HTTPS/反代
- [x] 下载管理：多任务并发、暂停/继续/重试、右上角 `×` 删除、清空确认、统一来源显示、中文阶段、下载峰值与完成/失败用时、任务历史持久化；删除任务时同步清理 `.part` 并通过 `config/pending-partial-cleanup.txt` 兜底，重启不再作为可续传条目残留
- [x] 下载管理历史持久化：`config/download-history.json` 保留完成/失败/暂停记录、峰值、来源、完成时间与用时，重启不丢失；运行中任务恢复为暂停可继续
- [x] UI 统一：概览摘要顺序与配色、CPU/内存占用条对齐；站点列表两行布局；设置页路径复制/状态徽标/缓存确认；日志页级别着色、搜索与排序；除日志页外移除页面刷新按钮并由侧栏导航自动刷新；统一弹窗外壳与快捷键/拖动行为
- [x] ANSI 终端状态与下载进度条
- [x] 多源并行测速、自动选源、失败回退、断点续传（VM 已验证）
- [x] GPUI spike：`gpui-kit =0.13.0` 在 GNU 下构建、窗口启动、点击、中文输入、DPI 通过
- [x] M2-01 只读骨架：运行时导航、已安装/可用版本、active 标记
- [x] M2-02 刷新与启用（VM 已验证）
- [x] M2-03 安装流程：可用版本安装、进度/阶段、完成后保持未激活
- [x] M2-04 删除与关于页：删除确认、版本图标操作、路径信息集中到关于（VM 已验证）
- [x] 深色模式：标题栏最小化按钮左侧切换，首次启动跟随系统并记住选择；深色采用浅一档的中性色避免近黑（VM 已验证）
- [x] 概览：应用内存、CPU 状态、内存状态实时显示（后两项为整机状态，非当前应用占用）；指标卡进度条对齐；运行时/站点/数据库/下载管理摘要卡可点击跳转
- [x] 日志页：应用日志与错误日志分离展示，级别着色/徽标、错误行高亮、关键字搜索、最新在前/时间正序切换，支持复制、刷新与分别清空
- [x] 设置页：PATH 加入/移除、下载缓存启用/禁用、缓存清理确认、VC++ 运行库只读检测（System32 DLL 优先，缺失项打开官方下载页）；路径等宽可复制、状态徽标
- [ ] 文档评审（进行中）
- [x] M0 技术验证（GPUI GNU 构建与中文输入/DPI、来源矩阵、shim 验证通过）
- [x] M1 核心闭环（CLI）
- [ ] M2 桌面 UI（M2-04 删除与关于页 VM 已验证；概览/日志/设置/下载管理已实现并打磨；Nginx 站点配置阶段 A 已完成；Nginx 站点运行层阶段 B 首版 VM 已验证通过；Tomcat 运行层阶段 A VM 已验证通过；Caddy 与数据库运行层待做；首启目录选择、来源顺序待做）
- [ ] M3 发布硬化

## 许可

待定。

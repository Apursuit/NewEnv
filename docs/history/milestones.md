# 阶段验收与早期决策

这里保留原 README 的已完成记录和早期 D 编号，便于按版本或编号追溯。当前任务见[路线图](../05-roadmap.md)。

## 历史验收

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
- [x] MariaDB 5 个版本（12.3.4、11.8.10、11.4.14、10.11.20、10.6.28）安装、切换、卸载（CLI 与 UI，VM 已验证；[本地运行与数据目录](../03-ux/mariadb.md)）
- [x] PostgreSQL 5 个版本（17.10、17.9、17.8、16.11、15.15）安装、切换、卸载（CLI 与 UI，17.10 VM 已验证；单源 EDB，不 initdb、不管理服务）
- [x] Node.js 3 个 LTS（26.15.0、24.24.0、22.24.0）安装、切换、卸载（CLI 与 UI，三个版本 VM 已验证；shim `node`/`npm`/`npx`，不 shim corepack）
- [x] Node.js legacy（20.20.2、18.20.8、16.20.2、14.21.3）安装、切换、卸载（VM 已验证通过）
- [x] MySQL 8.4.13.1 与 5.5–8.0 共 10 个版本；SHA-256 校验；国内源自动测速（阿里云/华为云/搜狐）与官方回退
- [x] LLVM MinGW 6 个 UCRT x64 版本；九个 shim（clang/gcc 等 + mingw32-make）；工具链自包含无需环境变量；激活时把运行时 DLL 投放进 `bin`，编译产物免配置即可运行；下载走 gh-proxy 代理加速（182 MB 约 85 秒），校验以官方 digest 为准；VM 编译验证通过
- [x] 可续传下载记录：启动扫描 `cache/downloads/*.part` 生成快照，下载管理页展示未完成的可续传条目（仅 `.part` 派生快照；任务历史另存 `config/download-history.json`）
- [x] 启用与停用分离：`newenv unuse <runtime>` 或 UI 点击对勾停用；shim 保留并提示未激活；llvm-mingw 停用时清除运行时 DLL
- [x] Caddy 运行层阶段 A（静态站点）：`newenv caddy-site list/add/edit/remove/enable/disable/start/reload/stop/status`；Caddyfile 生成与 `caddy validate` 前置校验、失败回滚、任意端口占用检测、reload 热应用；GUI「网站 → Caddy」只读站点列表与状态按钮；不含 PHP/HTTPS/反代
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
- [x] M0 技术验证（GPUI GNU 构建与中文输入/DPI、来源矩阵、shim 验证通过）
- [x] M1 核心闭环（CLI）

## 早期决策表



| 编号 | 决策 | 结论 | 影响 |
|---|---|---|---|
| D-01 | 安装根目录 | 首启或 `newenv init` 由用户选择，默认 `%LOCALAPPDATA%\NewEnv`；固定指针 `bootstrap.json` 位于该默认目录 | 目录布局、PATH、卸载、测试 |
| D-02 | PATH 接管方式 | 由用户选择是否加入；加入时前置到用户 PATH，移除时只删除 NewEnv 条目；可跳过、可撤销 | 首启/init 流程、shim 可用性 |
| D-07 | 状态模型 | `未安装 → 已安装未激活 → 已激活 → 损坏`；安装不自动激活 | CLI/UI 流程、shim、测试 |
| D-08 | 未激活 shim | 运行时已有安装版本时保留 shim；无 active 返回 `NotActive`；最后一个版本卸载后移除 shim | shim 生命周期、卸载 |
| D-09 | 活动版本卸载 | 选择替代版本，或“卸载并停用”；停用清空 active，不自动选择其他版本 | 卸载流程、状态一致性 |
| D-10 | PATH 语义 | 前置加入；移除只删除 NewEnv 条目；广播环境变更；系统级冲突由 `doctor` 提示 | PATH 实现、测试 |
| D-11 | 重新加载 | “重新加载”只读取本地 manifest 和状态，不联网；版本列表随应用更新 | UI 文案、manifest 维护 |
| D-12 | app/core 边界 | app 不做业务 IO；允许系统目录选择器、打开目录/日志、剪贴板等平台 UI 能力 | 分层实现 |
| D-13 | state.json 契约 | 记录 schemaVersion（2）、active、installed、commands、envOwnership（按变量名的用户环境变量所有权记录）；根目录只在 bootstrap；旧版 `javaHome` 读取时迁移到 `envOwnership.JAVA_HOME` | 状态读写、shim、系统生效 |
| D-14 | VC++ 运行库 | 做只读检测：设置页检查注册键并核对 System32 哨兵 DLL 是否实际存在，两者均满足才判定已安装；缺失项给出微软官方下载链接，由用户自行安装，NewEnv 不自动安装、不提权；运行时仍可能因缺 DLL 启动失败，按 smoke check 失败处理并给出诊断 | 设置页检测、smoke check 失败处理、错误提示 |
| D-15 | M1 初始化 | 增加 `newenv init` 与 `newenv config`；`newenv.exe` 位于 `<install_root>\bin` | M1 验收、CLI |
| D-16 | 包管理器边界 | 只提供运行时本体；不管理 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle | 范围、shim、测试 |
| D-17 | Java 范围与 JAVA_HOME | 首期 Temurin JDK 27.0.1.1+4 / 26.0.2.1+1（非 LTS）、11.0.33.1+1 / 17.0.21.1+2 / 21.0.13.1+2 / 25.0.5.1+2 LTS，以及 8u514-b01 / 8u512-b09 / 8u504-b01 / 8u502-b07 / 8u492-b09 / 8u482-b08，x64；激活时接管用户级 `JAVA_HOME`，先备份原值，停用/卸载时按条件恢复；不把 JDK `bin` 加入 PATH | Java 安装、激活、卸载、shim |
| D-18 | Nginx 范围 | 首期收录 Windows 官方 zip：mainline 1.31.11、stable 1.30.9、legacy 1.28.3–1.0.15，共 17 个版本，x64；官方源 + 华为云镜像；运行时只做下载、解压、删除与全局切换，不启动/停止/重载服务；站点配置（阶段 A）仅修改 `conf/nginx.conf` 的受控 include 标记块，启用清单为 `config/nginx/enabled.conf` | Nginx 安装、切换、卸载、shim、UI、站点配置 |
| D-19 | MariaDB 范围 | 首期收录 Windows 官方 zip（archive）：12.3.4 stable、11.8.10 / 11.4.14 / 10.11.20 / 10.6.28 LTS，x64；官方源 + 阿里云镜像；安装仅管理文件，首次启动初始化，按完整版本独立保存数据和配置，不注册系统服务 | MariaDB 安装、切换、卸载、shim、UI |
| D-20 | PostgreSQL 范围 | 首期收录 EDB 官方 Windows binaries zip：17.10 / 17.9 / 17.8 / 16.11 / 15.15，x64；单源（无国内镜像）；只做下载、解压、删除与全局切换，不 initdb、不注册或启停服务，只 shim 客户端 `psql`/`pg_dump` | PostgreSQL 安装、切换、卸载、shim、UI |
| D-24 | LLVM MinGW 范围 | 首期收录 6 个版本（20261202 / 20261117 / 20261104 / 20261020 / 20261006 / 20260602），UCRT x64；SHA-256 取 GitHub asset digest；shim 九个命令（clang/clang++/gcc/g++/cc/c++/c99/c11/mingw32-make）；工具链自包含，无需 CPATH/LIBRARY_PATH/GCC_EXEC_PREFIX；不 shim 内部 clang-23.exe 与交叉前缀工具；不含 cmake；VM 实测通过 | LLVM MinGW 安装、切换、卸载、shim、UI |
| D-25 | GitHub 代理加速 | 大文件下载引入 `gh-proxy.com` 拼接代理（priority 10），官方源保留为 20，清华镜像仅对存在该版本的条目用 30；校验值仍取官方 digest，代理仅作传输通道；实测 182 MB 用时 85 秒且 SHA-256 与官方一致；同时记录小文件 7 代理逐字节比对一致，排除篡改误判 | LLVM MinGW 下载源、后续大包运行时 |
| D-23 | 状态单写者 | `state.json` 的所有写操作经唯一 writer 线程串行执行 load → modify → atomic save；唯一例外是 `config.rs` 的 `init` 分支——writer 尚未启动，需写入初始空状态，此后所有写操作均走 writer；消除并发安装完成时的状态覆盖 | 安装/启用/删除并发一致性 |
| D-22 | 下载管理 | 安装任务并发，不因单个下载阻塞其它操作；任务条显示中文阶段、结构化来源（前缀弱化/主体强调）、实时速度/峰值与完成/失败用时，右上角 `×` 删除、失败可重试；任务历史持久化到 `config/download-history.json`（含完成/失败/暂停、峰值、来源、完成时间与用时），运行中恢复为暂停可继续；删除/清空任务同步清理对应 `.part`，被占用时记录 `config/pending-partial-cleanup.txt` 并在启动加载前兜底清理；来源显示统一由 core 注册表格式化（`下载源：TUNA · 清华大学（host）` / `官网：Go（host）` / `本地缓存`） | 下载管理页、core 取消标志、任务历史与残留清理 |
| D-21 | Node.js 范围 | 首期收录官方 Windows zip：26.15.0 / 24.24.0 / 22.24.0 三个 LTS，以及 legacy LTS 最终版 20.20.2 / 18.20.8 / 16.20.2 / 14.21.3，x64；官方 + TUNA / 腾讯云 / 南京大学 / npmmirror（26 与 legacy 另有华为云，24/22 无文件）；shim `node`/`npm`/`npx`，`npm`/`npx` 由 `node.exe` 执行 JS 入口，不生成 `.cmd`，不 shim `corepack`；`npm i -g` 的全局包随版本删除 | Node.js 安装、切换、卸载、shim、UI |
| D-26 | Nginx 站点配置（阶段 A） | `config/sites.json` schema 2（站点不保存 Nginx 版本；v1 自动迁移）；所有站点生成 `config/nginx/sites/<id>.conf`，启用清单 `config/nginx/enabled.conf`；写前备份、`nginx -t` 校验与回滚；新建/编辑/启动/重启/停用直接执行，删除保留确认；不做伪静态模板、HTTPS、站点级 php.ini | 站点配置、UI、测试 |
| D-27 | Nginx 站点运行层（阶段 B 首版） | 统一使用全局启用的单个 Nginx 版本（网站 → Nginx 顶部下拉选择已安装 Nginx 版本，切换版本时校验现有站点配置并事务切换，失败回滚）；Windows Job Object（KILL_ON_JOB_CLOSE）+ 进程树、PID/可执行路径校验；每站点独立 `php-cgi.exe`，持久化端口，日志写 `logs/sites/<id>/php-cgi.log`；网站 → Nginx 顶部统一显示 Nginx 运行状态并提供启动/重启/停止，站点行只保留编辑/启用禁用/删除；启动先 php-cgi 后 Nginx，停止先 Nginx 后 php-cgi，最后站点禁用后自动停止 Nginx；失败回滚配置与运行状态；不显示 PID、不注册系统服务、不自动改防火墙、不提权 | 运行层、UI、测试 |
| D-28 | Tomcat 运行层（阶段 A 首版） | 全局单 Tomcat 版本，跟随全局启用 Java 并做启动前兼容性检查；网站 → Tomcat 顶部下拉选择已安装 Tomcat 与已安装 Java 版本（Java 修改全局启用 Java），不再显示版本文列表，运行/启动中禁用下拉；`catalina.bat run` + Job Object 异步启动；只读解析 `conf/server.xml` HTTP/shutdown/connector 端口并检测占用，不修改 `server.xml`、不做应用部署/端口编辑；停止优先 `shutdown.bat` 超时终止；控制台日志写版本目录 `logs/newenv-console.log`；顶部状态与启动/重启/停止 + 打开 webapps/conf/logs，环境 → Tomcat 保持版本列表页；运行中禁止切换/停用/卸载；2026-12-16 VM 验证通过 | 运行层、UI、测试 |

### 当时的待确认项

以下决策会影响实现，文档中已给出推荐方案，但需要项目所有者确认或在 M0 验证后锁定：

| 编号 | 决策 | 推荐 | 影响 | 最晚确认时间 |
|---|---|---|---|---|
| D-03 | Python 发行版 | Python 3 使用官方 embeddable（stable 3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9；legacy 3.10.11 / 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4）；Python 2.7.18 使用官方 NuGet 包 `python2`（legacy，`nuget-x64`，源为 NuGet 官方 + nuget.azure.cn，需 VC++ 2008 x64 运行库 MSVCR90.dll）；只验证 `python.exe` 与布局；pip/venv 用户负责 | Python 运行时可用性 | MVP 已采用 |
| D-04 | PHP 来源 | 官方源优先；国内镜像可用性由 M0 验证 | 首期是否保留 PHP | M0 结束前 |
| D-05 | GPUI + GNU 兼容性 | M0 实测；不通过则暂停 UI，核心/CLI 继续 | M2 是否可开始 | M0 结束前 |
| D-06 | 版本收录范围 | 每个运行时保留最近 3 个 minor 的最新 patch；PHP 5.5.38–8.3.37 的最终 patch 作为 legacy 单独维护，不占 3 minor | 版本列表长度、维护成本 | M1 开始前 |

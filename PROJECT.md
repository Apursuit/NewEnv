# DevHub 项目说明

> 本文是**当前里程碑的唯一事实来源**。README 与 docs 中的愿景、设想若与本文冲突，以本文为准。
>
> 状态：草案（待评审）｜最后更新：2026-12-15

## 1. 项目目标

为 Windows 开发者提供一个绿色、无需管理员权限的本地运行时管理器，首期解决常见开发运行时的多版本下载、安装、卸载与全局切换；M2 起加入 Nginx 站点配置（阶段 A），只管理配置，不启停进程。

## 2. 首期范围

| 能力 | 首期是否包含 | 说明 |
|---|---|---|
| PHP / Python / Go | 是 | 仅 x64；版本由 manifest 收录 |
| Nginx | 是 | Windows 官方 zip，mainline 1.31.11、stable 1.30.9、legacy 1.28.3–1.0.15，共 17 个版本；运行时只做下载、解压、删除与全局切换，不管理启停；站点配置见下条 |
| Nginx 站点配置（阶段 A） | 是 | `config/sites.json` schema 2 保存站点定义（不包含 Nginx 版本）；所有站点生成 `config/nginx/sites/<id>.conf`，启用清单写入 `config/nginx/enabled.conf`；受控 include、写前备份、`nginx -t` 校验与失败回滚；新建/编辑/启动/重启/停用直接执行，删除保留确认；不做伪静态模板、HTTPS、站点级 php.ini |
| Nginx 站点运行层（阶段 B 首版） | 是（VM 验证通过） | 站点统一使用全局启用的单个 Nginx 版本（「网站 → Nginx」顶部下拉直接选择已安装 Nginx 版本，与「环境 → Nginx」共用同一全局版本；切换时先校验现有站点配置，运行中时事务切换单实例 Nginx，失败回滚旧版本）；顶部统一显示 Nginx 运行状态并提供启动/重启/停止，站点行只保留编辑、启用/禁用、删除；每站点 PHP 独立 `php-cgi.exe` 进程（持久化 FastCGI 端口，stdout/stderr 写 `logs/sites/<id>/php-cgi.log`）；Windows Job Object 生命周期、PID/可执行路径校验、进程树清理、端口占用检测；最后一个启用站点禁用后停止 Nginx；不显示 PID、不做自动防火墙/系统服务/提权 |
| Tomcat 运行层（阶段 A 首版） | 是（VM 验证通过） | 全局单 Tomcat 版本，跟随全局启用 Java 并在启动前做版本兼容性检查；「网站 → Tomcat」顶部提供已安装 Tomcat 与已安装 Java 下拉选择（Java 下拉修改全局启用 Java，即与「环境 → Java」共用同一状态）、运行状态、启动/重启/停止与打开 webapps/conf/logs，页面不再显示版本文列表；运行/启动中禁用版本下拉；`catalina.bat run` 启动（显式 `CATALINA_HOME`/`CATALINA_BASE`/`JAVA_HOME`），Job Object 托管进程树并异步等待 HTTP 端口；只读解析 `conf/server.xml` 的 HTTP/shutdown/connector 端口并检测占用；不修改 `server.xml`、不做应用部署/端口配置；停止优先 `shutdown.bat`，超时后终止进程树；控制台日志写 `<tomcat_root>\logs\devhub-console.log`；「环境 → Tomcat」保持版本列表页 |
| MariaDB | 是 | Windows 官方 zip（archive）+ 阿里云镜像，12.3.4 stable、11.8.10 / 11.4.14 / 10.11.20 / 10.6.28 LTS，共 5 个版本；只做下载、解压、删除与全局切换，不初始化数据目录、不管理服务 |
| PostgreSQL | 是 | EDB 官方 Windows binaries zip，17.10 / 17.9 / 17.8 / 16.11 / 15.15，共 5 个版本；单源（无国内镜像）；只做下载、解压、删除与全局切换，不 initdb、不管理服务 |
| Java | 是（11 / 17 / 21 / 25 LTS + 27 / 26 + 8） | Eclipse Temurin JDK 27.0.1.1+4、26.0.2.1+1、11.0.33.1+1、17.0.21.1+2、21.0.13.1+2、25.0.5.1+2、8u514-b01、8u512-b09、8u504-b01、8u502-b07、8u492-b09、8u482-b08 x64；接管用户级 `JAVA_HOME` |
| PHP legacy | 是（研究/兼容） | PHP 5.5.38–8.3.37 的最终 patch（5.5/5.6、7.0–7.4、8.0–8.3），EOL；安装时警告 |
| Python | 是（stable + legacy） | 官方 embeddable：stable 3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9；legacy 3.10.11 / 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4；官方 NuGet `python2` 2.7.18（legacy，`nuget-x64`，需 VC++ 2008 x64/MSVCR90.dll）；EOL 仅兼容/研究；pip/venv 用户负责 |
| 多版本共存 | 是 | 每个运行时同时保留多个版本 |
| 全局激活/切换 | 是 | 每个运行时一个 active 版本 |
| 下载与校验 | 是 | 官方源优先，镜像回退，SHA-256 校验 |
| 安装/卸载 | 是 | 绿色解压运行时本体；不包含包管理器/虚拟环境；卸载清理版本目录与记录 |
| 安装位置 | 是（用户选择） | 首启或 `devhub init` 由用户选择安装根目录，默认 `%LOCALAPPDATA%\DevHub` |
| PATH 注入 | 是（可选） | 首启或 `devhub init` 由用户选择是否加入；仅用户 PATH，仅一个 shim 目录，可撤销 |
| JAVA_HOME 接管 | 是（随 Java 启用） | 指向 JDK 根目录；已有非 DevHub 值先备份，CLI 提示、UI 不额外提示；停用/删除时恢复 |
| 包管理器/生态工具 | 否 | pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle 等由用户自行管理 |
| 项目级切换 | 否 | 后续版本 |
| 数据库初始化/服务管理 | 否 | 后续版本；数据库运行时本体已支持 |
| hosts 自动写入 | 否 | 站点域名只写 `server_name`；hosts 由 UAC 打开 Notepad 手动编辑 |
| 站点进程启停（Nginx/php-cgi） | 是（阶段 B 首版） | 页面顶部全局 Nginx 启动/重启/停止状态条；站点行仅编辑/启用禁用/删除；每站点独立 php-cgi；Job Object + PID/路径校验；失败回滚 |
| 站点高级配置/伪静态/HTTPS/站点级 php.ini | 否 | 阶段 C |
| 其他 Java vendor、未收录运行时 | 否 | 后续版本 |
| 自动更新 DevHub | 否 | 后续版本 |

详细用户故事与验收标准见 [docs/01-product/scope.md](docs/01-product/scope.md)。

## 3. 首期验收（摘要）

在干净 Windows 11 x64、普通用户、无管理员权限的环境下：

1. 首启或 `devhub init` 能选择安装根目录（默认 `%LOCALAPPDATA%\DevHub`），并能选择是否把 shim 目录加入用户 PATH；
2. 能安装 PHP、Python、Go、Java、Nginx、MariaDB、PostgreSQL、Node.js 各至少一个版本；安装完成后状态为“已安装未激活”，不自动改变 active；
3. 能通过界面“启用此版本”或 `devhub use` 显式启用；shim 每次调用读取当前 active，同一终端中 `php -v`、`python -V`、`go version`、`java -version`、`nginx -v`、`mariadb --version`、`psql --version`、`node -v` / `npm -v` / `npx -v`、`sqlite3 --version` 即指向已启用版本；Java 启用后 `JAVA_HOME` 指向 JDK 根目录；
4. 同一运行时安装两个版本并切换，命令输出随之变化；
5. 删除非活动版本后，文件与安装记录清理干净；删除活动版本时必须选择替代版本或“删除并停用”，不产生悬空 active；
6. 校验失败、断网、磁盘不足、文件占用时，应用不损坏已有安装，并给出可行动的错误提示；
7. 全流程不触发 UAC，不写系统级 PATH，不建软链接。

完整验收矩阵见 [docs/04-quality/test-matrix.md](docs/04-quality/test-matrix.md)。

> 若 M0 决定延期 PHP，必须先更新本文的范围与验收标准，再调整实现和文档；不得只改代码不改文档。

## 4. 关键约束

- 平台：Windows 10 22H2+ / Windows 11，x64；ARM64 暂不支持。
- 权限：普通用户；首期不实现需要提权的功能。
- 工具链：`stable-x86_64-pc-windows-gnu`；首期不使用 MSVC。
- UI：GPUI + GPUI Kit，锁定 `gpui-kit = "=0.13.0"`（上游快照 `gpui-pre 0.3.16`）；GPUI 只依赖 core 的公开接口。
- 安装根目录：首启或 `devhub init` 由用户选择，默认 `%LOCALAPPDATA%\DevHub`；固定指针 `bootstrap.json` 位于 `%LOCALAPPDATA%\DevHub`。
- 状态模型：`未安装 → 已安装未激活 → 已激活 → 损坏`；安装不自动激活。
- 只管理运行时本体；adapter/manifest 是内部实现，用户无需提供；不安装、升级、检测 pip/venv、Composer、GOPROXY/GOTOOLCHAIN、Maven/Gradle 等生态工具。Node.js 例外：`npm`/`npx` 随发行包自带，作为运行时命令一起 shim，但不管理 npm 全局包、不改 registry 配置。
- Nginx 运行时本体只按文件管理（下载、解压、删除、全局切换）；站点统一使用 `state.json` 中 active 的全局 Nginx 版本，站点配置不保存 Nginx 版本；站点配置只修改 `conf/nginx.conf` 的受控 include 标记块（写前备份，旧 `sites/*.conf` 块自动迁移），站点配置文件位于 `config/nginx/sites/`，启用清单为 `config/nginx/enabled.conf`；阶段 B 运行层只维护单个 Nginx 实例，由 Job Object 托管 Nginx 与每站点 `php-cgi.exe` 进程；切换全局 Nginx 版本时先校验现有站点配置，再停止旧实例、启动新实例，失败回滚；不注册系统服务、不自动修改防火墙、不提权；`bin\nginx.exe` 仅转发命令（如 `-v`、`-t`），无参数运行会启动服务，由用户自行负责。
- Tomcat 当前为文件管理 + 全局单版本运行层：跟随全局启用的 Java 并做兼容性检查（Tomcat 11→Java 17+、10.1→Java 11+、10.0/9.0→Java 8+、8.x→Java 7+、7.0 及更早使用 Java 8）；启动 `catalina.bat run`，只读解析 `conf/server.xml` 端口（不修改该文件、不做应用部署/端口编辑）；Job Object 托管进程树，停止优先 `shutdown.bat`，超时后强制终止；控制台日志写入版本目录 `logs\devhub-console.log`；Tomcat 运行中禁止切换/停用/卸载当前版本（先停止）。
- MariaDB 只按文件管理：不运行 `mariadb-install-db`、不初始化数据目录、不注册或启停服务；只 shim 客户端 `mariadb`/`mysql`，服务端 `mariadbd`/`mysqld` 不创建 shim。
- PostgreSQL 只按文件管理：不运行 `initdb`、不注册或启停服务；只 shim 客户端 `psql`/`pg_dump`，`postgres`/`pg_ctl`/`initdb` 不创建 shim；依赖系统 VC++ 2015-2022 x64 运行库（包内不自带）。
- Node.js 只按文件管理：shim `node`、`npm`、`npx` 三个命令，`npm`/`npx` 由同目录 `node.exe` 执行 `node_modules\npm\bin\*.js`，不生成 `.cmd`；不 shim `corepack`（Node 25+ 已移除，22/24 需要时用户自行安装）；`npm i -g` 的全局包装在版本目录内，卸载该版本会一并删除。
- 日志固定写入 `<install_root>\logs\`：`app.log`（应用操作）、`error.log`（错误）；超过 5 MB 轮转为 `.log.1`，读取只取尾部 256 KB 内的最近 300 行。
- 不建软链接；PATH 由用户选择是否加入，只注入 `<安装根目录>\bin`，前置到用户 PATH，移除时只删除 DevHub 条目。Java 不使用 JDK `bin` 作为 PATH 条目，而是通过 shim 暴露命令。
- 下载任务并发：安装不再互斥，下载只占用其自身版本行，同一页面其它版本按钮保持可用（待确认删除仍暂锁整页），暂停/继续依赖 `.part` 断点续传；下载管理页每条记录为带边框卡片，左侧状态色条区分进行中/暂停/完成/失败；清空记录时若存在未完成或暂停任务须二次确认；
- `state.json` 由单写者线程独占：所有安装/启用/删除的状态变更以闭包提交给唯一 writer，串行执行 load → modify → atomic save；代码中不得出现第二处 `State::save`；
- 运行时静态能力集中在 `devhub-core::capabilities`（命令、shim 环境变量、用户环境变量接管、共享 DLL 投放等）；安装/启用/停用/卸载只修改已安装与选择数据，系统生效由 `apply::reconcile` 统一计算并应用；`state.json` schema 2 用 `envOwnership` 键值记录接管的用户环境变量（当前为 `JAVA_HOME`），旧 `javaHome` 字段读取时自动迁移；
- 用户级 `JAVA_HOME` 随 Java 启用指向 JDK 根目录；已有非 DevHub 值先备份，CLI 提示、UI 不额外提示；停用/删除时仅当当前值仍由 DevHub 管理才恢复，避免覆盖用户后续手动修改。
- VC++ 运行库只做只读检测（设置页以 System32 哨兵 DLL 为主、注册表为辅，缺失项打开官方下载页），DevHub 不自动安装、不提权；运行时仍可能因缺 DLL 启动失败，按 smoke check 失败处理并给出诊断信息。
- 运行时来源以 manifest 为准，不在 UI 中实时抓取网页；概览“重新加载”只读取本地清单和状态。

## 5. 里程碑

| 里程碑 | 目标 | 状态 |
|---|---|---|
| M0 | 技术验证与来源可用性矩阵 | 已完成（GPUI GNU 与中文输入/DPI、来源矩阵、shim 验证通过） |
| M1 | 核心闭环（CLI） | 已完成（全部运行时 CLI 闭环与多源测速/续传均 VM 验证通过，含 JDK 27/26 与 8u502/8u492/8u482、Python 3.15.3 与 3.5–3.9 legacy 及 2.7.18、Go 1.25.14 / 1.24–1.20 legacy、Node.js 20/18/16/14 legacy） |
| M2 | GPUI 桌面 UI | 进行中（M2-04 删除与关于页 VM 已验证；概览、日志页、设置页、下载管理页已实现并完成 UI 打磨；Nginx、Tomcat、MariaDB、PostgreSQL、SQLite、Node.js、MySQL、Caddy、LLVM MinGW 已接入；Nginx 站点配置阶段 A 已完成；Nginx 站点运行层阶段 B 首版 VM 验证通过；Tomcat 运行层阶段 A 首版 VM 验证通过；Caddy 与数据库服务运行层待做；首启目录选择与来源顺序待做） |
| M3 | 发布硬化 | 未开始 |

详见 [docs/05-roadmap.md](docs/05-roadmap.md)。

## 6. 文档索引

见 [docs/00-index.md](docs/00-index.md)。

## 7. 变更记录

| 日期 | 变更 |
|---|---|
| 2026-12-11 | 初稿；明确首期边界、GNU 工具链约束、文档体系 |
| 2026-12-11 | 安装根目录改为用户首启选择（默认 `%LOCALAPPDATA%\DevHub`）；PATH 是否接管由用户选择；补充项目结构文档 |
| 2026-12-11 | 确认状态模型与安装/激活分离；增加 M1 `init`；明确未激活 shim、活动版本卸载、PATH 可逆、本地重新加载、app/core 边界和 `state.json` 契约；首期不做 VC++ 运行库检查 |
| 2026-12-11 | 收缩产品边界：只提供运行时本体；pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN 等由用户负责；adapter/manifest 仅为内部实现 |
| 2026-12-12 | 首期增加 Java 11（Temurin x64）：安装/激活/卸载、shim、用户级 `JAVA_HOME` 备份与恢复；Java 8 与其他 vendor 仍不在首期 |
| 2026-12-12 | Java 11 通过 VM 验证，补充 Temurin 17.0.21.1+2 / 21.0.13.1+2 LTS；JDK 8 与其他 vendor 仍不在首期 |
| 2026-12-12 | Java 17/21 通过 VM 验证，补充 Temurin 25.0.5.1+2 LTS；JDK 8 与其他 vendor 仍不在首期 |
| 2026-12-12 | Java 25 通过 VM 验证；UI 文案调整：下载完成、启用版本、确认删除 |
| 2026-12-12 | 补充 Temurin 8u514-b01；Java 命令按版本实际文件生成，缺失命令给出明确提示 |
| 2026-12-12 | 补充 Temurin 8u512-b09 / 8u504-b01；JDK 8 不再显示旧版提示，保持克制 |
| 2026-12-12 | Java 8u512/8u504 通过 VM 验证；深色模式通过 VM 验证 |
| 2026-12-12 | 新增首页（应用内存/CPU/整机内存）、日志页（应用/错误分离、复制/分别清空、来源主机）、设置页（PATH/缓存启用与清理）；PHP 全版本 VM 验证通过 |
| 2026-12-12 | 增加 Nginx 运行时：官方 zip + 华为云镜像，17 个版本（mainline 1.31.11、stable 1.30.9、legacy 1.28.3–1.0.15），CLI 与 UI（侧边栏、图标）接入，VM 验证通过；只管理文件，不管理启停与配置 |
| 2026-12-12 | 增加 MariaDB 运行时：官方 archive + 阿里云镜像，5 个版本（12.3.4、11.8.10、11.4.14、10.11.20、10.6.28），CLI 与 UI 接入，VM 验证通过；只管理文件，不初始化数据目录、不管理服务；toast 改为只显示单句结果，shim 提示改写入日志 |
| 2026-12-12 | 增加 PostgreSQL 运行时：EDB 官方 zip，5 个版本（17.10、17.9、17.8、16.11、15.15），CLI 与 UI 接入，17.10 VM 验证通过；单源（无国内镜像）；只 shim `psql`/`pg_dump`，不 initdb、不管理服务 |
| 2026-12-12 | UI 修复：进度条阶段文案改为短词并优先显示下载百分比；删除改后台线程，不再阻塞界面；日志页每块清空后加刷新，日志行按窗口宽度自动换行 |
| 2026-12-12 | 增加 Node.js 运行时：官方 + 清华 zip，26.15.0 / 24.24.0 / 22.24.0 三个 LTS，CLI 与 UI 接入，三个版本 `node -v`/`npm -v`/`npx -v` VM 验证通过；shim `node`/`npm`/`npx`，用 `node.exe` 执行 npm/npx 的 JS 入口，不生成 `.cmd`；不 shim corepack |
| 2026-12-12 | 日志改为固定 `app.log`/`error.log`，清空改为截断保留文件；超过 5 MB 轮转，读取只取尾部 256 KB，避免日志无界增长和大文件全量读入 |
| 2026-12-13 | 新增下载管理：多任务并发下载，运行时按钮不再因单个下载而全局禁用；下载管理页显示来源/速度/进度，支持暂停/继续/删除/清空（含未完成任务确认）；core 的下载与校验循环支持取消标志 |
| 2026-12-13 | 修复同页面下载占用兄弟版本：版本行按自身任务禁用/显示进度，暂停态独立标识；下载管理页每条记录补边框与状态色条（进行中蓝/暂停黄/完成绿/失败红） |
| 2026-12-13 | 设置页新增只读运行库检测：以 System32 哨兵 DLL 为主、注册表为辅检查 VC++ 2012/2013/2015-2022 x64，缺失项打开官方下载页；DevHub 不执行安装。VM 实测注册表键缺失但 DLL 齐全，纯注册表方案误报，故改为 DLL 优先 |
| 2026-12-13 | UI 文案收敛：关于页移除版权与商标区块（后续统一管理）；侧栏底部移除 M1/M2 里程碑标记与根目录信息；错误日志不暴露 `smoke check` 字样，统一显示 `error:` 与具体错误，校验阶段文案改为 `verifying runtime` |
| 2026-12-13 | 设置页与关于页加垂直滚动条，内容超出窗口高度时可滚动查看（此前被外层 `overflow_hidden` 截断） |
| 2026-12-13 | `state.json` 改为单写者模型，消除并发安装完成时的 read-modify-write 覆盖；修复 MySQL 5.7 smoke check 缺 VC++ 运行库时弹出系统错误框阻塞安装线程，并按版本给出准确的运行库提示 |
| 2026-12-13 | 首页标签「CPU 占用」「内存占用」改为「CPU 状态」「内存状态」，明确为整机状态，避免误读为当前应用占用；同步 README、UX 流程与测试矩阵 |
| 2026-12-13 | 新增 LLVM MinGW 运行时：6 个 UCRT x64 版本（20261202 / 20261117 / 20261104 / 20261020 / 20261006 / 20260602），SHA-256 取 GitHub asset digest；shim 九个命令（clang/clang++/gcc/g++/cc/c++/c99/c11/mingw32-make）；工具链自包含，无需环境变量；VM 编译验证通过 |
| 2026-12-13 | LLVM MinGW 下载源改为代理优先：gh-proxy.com 拼接（priority 10）→ 官方（20）→ 清华镜像（30，仅 20260602 存在）；实测 182 MB 用时 85 秒、SHA-256 与官方 digest 完全一致；小文件 7 个代理逐字节比对一致，确认此前「篡改」判断实为网络截断误判；校验仍以官方值为准，代理仅作传输通道 |
| 2026-12-13 | 修复 MariaDB / MySQL 命令冲突：新增 `COMMAND_OWNERS` 归属表（`mysql`/`mysqldump`/`mysqladmin` 按 MySQL → MariaDB 优先级解析，不再依赖列表顺序）；卸载时按「另一提供者是否仍安装」决定是否保留共享 shim，避免误删对方命令；MariaDB 补 `mysqldump`/`mysqladmin`（VM 实测 12.3.4 包内含这两个 exe）；新增 5 个单元测试与 3 个用例 |
| 2026-12-13 | 侧边栏运行时顺序调整为 Python / Node.js / Java / Go / LLVM MinGW / PHP / MySQL / MariaDB / PostgreSQL / Nginx |
| 2026-12-14 | LLVM MinGW 运行时 DLL 投放：激活时把工具链 `bin` 下非私有 DLL（`libc++`/`libunwind`/`libwinpthread-1`/`libomp`/`asan_dynamic`）硬链接到 `DevHub\bin`，编译产物无需手动配置 PATH 即可运行；排除 `libLLVM-*`/`libclang-cpp`/`liblldb`/`libpython*`/`libffi-*`；切换版本时整体替换，卸载最后一个版本时清除 |
| 2026-12-14 | 新增可续传下载记录：启动时扫描 `cache/downloads/*.part`，派生快照写入 `config/downloads.json`，下载管理页展示可续传条目（版本、大小、百分比）；快照每次重写，磁盘 `.part` 为唯一权威来源 |
| 2026-12-14 | 修复三处问题：① `.part` 命名是替换扩展名（`a.zip` → `a.part`），扫描改按主干匹配，修复「未知来源」；② 暂停被误判为源失败导致来源逐个回退，现检测取消标志直接返回；③ 断点行与任务行去重，点「继续」不再新增重复记录 |
| 2026-12-14 | 支持停用（取消激活）：新增 `devhub unuse <runtime>` 与 UI 对勾按钮，从 `state.active` 移除；shim 保留并提示「installed but not active」；llvm-mingw 停用时清除投放的运行时 DLL |
| 2026-12-12 | 统一 `format_bytes` 到 core（1024 进制，GB/MB/KB 对齐任务管理器）；日志页刷新按钮对齐运行时页、去掉侧边栏分隔线、应用内存改用专用工作集口径 |
| 2026-12-14 | CLI 帮助文本对齐当前十个运行时，补全 install/use/uninstall 的 `llvm-mingw` 用法，移除过期的 skeleton/GPUI 描述；`downloads.json` 的 `updatedAt` 统一为 RFC 3339 UTC（快照 `schemaVersion` 2，旧快照读取时视为空并在刷新时重建） |
| 2026-12-14 | 修复 UI 启用后无法停用：停用按钮此前复用了 `can_activate`，已启用时恒为禁用；拆出 `can_deactivate`，并将激活态对勾改为 `success().outline()` 绿色样式 |
| 2026-12-14 | UI 导航重构：侧栏改为概览 / 运行时 / 数据库 / 网站 / 下载管理 / 日志 / 设置 / 关于；运行时、数据库、网站页内左侧二级列表切换具体运行时，进入分类默认选中第一个（Python / MySQL / Nginx）；「首页」改名「概览」 |
| 2026-12-15 | 解耦实现：新增运行时静态能力表（命令、shim 环境变量、用户环境变量接管、DLL 投放、默认变体），adapter 只保留安装校验职责；启用/停用/卸载改为纯数据变更 + `apply::reconcile` 统一应用环境变量、共享 DLL 与过期 shim；`state.json` schema 2 用 `envOwnership` 键值对取代专用 `javaHome` 字段并兼容旧状态迁移；Java 停用现在按文档语义恢复/清除 `JAVA_HOME`（外部修改不覆盖）；CLI shim 环境变量改为能力表驱动；补充 `time` 的 `parsing` feature 使既有下载时间单测可编译通过 |
| 2026-12-15 | 接入 Apache Tomcat：manifest 增加 11.0.30 / 10.1.63 / 9.0.125（`-windows-x64.zip`，archive.apache.org + 清华 + 阿里云）；新增 `TomcatAdapter`（布局校验 `bin\catalina.bat`/`lib\catalina.jar`/`conf\server.xml`，不做动态 smoke、不创建 shim，仅文件管理与默认版本）；能力表增加无命令、可选默认版本的 tomcat 条目；接入 CLI 与 GUI「网站」二级列表（Nginx 在前、Tomcat 在后）、Tomcat Logo 与文档；无命令运行时启用/停用提示改为默认版本文案 |
| 2026-12-15 | 扩充 Tomcat 至 15 个版本：新增历史分支最终版与漏洞边界版本 5.5.36 / 7.0.79 / 7.0.99 / 7.0.109 / 6.0.53 / 8.0.52 / 8.0.53 / 8.5.50 / 8.5.100 / 9.0.30 / 10.0.0 / 10.0.27；5.5.36 使用通用 zip 并兼容旧布局 `server\lib\catalina.jar`；历史版本主要走华为云镜像（已确认华为云镜像 Tomcat 6–11 历史归档；5.5.36 与 7.0.79 仅 archive.apache.org），当前 9.0.125/10.1.63/11.0.30 保留清华/阿里云并增加华为云源；下载包均计算 SHA-256 并与官方 md5/sha1/sha512 交叉校验；GUI 来源标签补充“华为云” |
| 2026-12-15 | 修复缓存命中来源显示「探测中」：`ensure_archive` 的完整缓存命中与完整 `.part` 命中分支补发 `selected_source("cache")` 事件，使 GUI 任务来源与 CLI 输出正确显示本地缓存 |
| 2026-12-15 | 新增 SQLite 运行时：7 个版本（3.55.0 / 3.54.1 / 3.53.4 / 3.52.0 / 3.51.3 / 3.50.4 / 3.44.2），官方 `sqlite-tools-win-x64` zip（根目录直出 `sqlite3.exe`，stripPrefix 为空），官方单源；已核查华为云/清华/阿里云/腾讯云/中科大/北外/南大等常见国内镜像均未镜像 SQLite 下载文件（`sqlite.ac.cn` 仅 302 跳转官方），故暂保持官方源并在文档记录；新增 `SQLiteAdapter`（`sqlite3 --version` smoke check）、能力表 `sqlite` 条目（shim `sqlite3`）、CLI/GUI 接入与 SQLite Logo（数据库二级列表顺序 MySQL / MariaDB / PostgreSQL / SQLite） |
| 2026-12-15 | 启用提示精简：GUI 启用成功 toast 改为“已启用 X Y”，去掉“新开终端后生效”和无命令运行时括号说明；CLI `unuse` 去掉“open a new terminal”提示；文档同步说明 shim 每次调用读取最新 active，同一终端即时生效（PATH 变更仍需新终端） |
| 2026-12-15 | 接入 Caddy：4 个版本（2.11.9 / 2.11.8 / 2.11.7 / 2.11.4），官方 GitHub Release `caddy_<ver>_windows_amd64.zip`（根目录含 `caddy.exe`，stripPrefix 为空）；源为 `gh-proxy.com` 代理（priority 10）+ GitHub 官方（priority 20），SHA-256 取 GitHub Release asset digest（`sha256:...`），代理/官方下载均严格校验并在失败时回退；新增 `CaddyAdapter`（`caddy version` smoke check）、能力表 `caddy` 条目（shim `caddy`）、CLI/GUI 接入与 Caddy Logo（网站二级列表顺序 Nginx / Tomcat / Caddy）；GUI 来源标签补充“GitHub 代理” |
| 2026-12-15 | 实现 Nginx 站点配置（阶段 A）：新增 `devhub-core::sites`（`sites.json` schema 1、站点字段校验、冲突规则、端口 9000–9100 自动持久化分配、生成站点 `.conf`、受控 include 标记块 patch/diff/备份、`nginx -t` 校验与回滚）；站点 UI 仅位于「网站 → Nginx」版本页新增「版本 / 站点」Tab（环境 → Nginx 保持原样），新增/编辑站点使用弹窗，新建默认不启用但保存前必须通过校验（禁用站点用临时配置做 `nginx -t`）；域名仅写 `server_name`，hosts 由“修改 hosts”按钮弹 UAC 后手动编辑；引用站点版本的 Nginx/PHP 禁止卸载；删除站点清理配置和日志目录；阶段 A 不启动/停止 Nginx/php-cgi、不做伪静态模板与 HTTPS |
| 2026-12-15 | 站点配置 UI 反馈修正：网站 → Nginx 直接展示站点管理、不再展示版本（环境 → Nginx 保留版本页）；弹窗增加可拖动标题栏与关闭按钮；精简新建/编辑表单说明文案（保留域名输入提示）；站点启用复选框移到删除按钮右侧；卸载被引用 PHP/Nginx 失败改用无前缀 `Blocked` 错误，避免删除失败提示出现多个冒号 |
| 2026-12-15 | 站点列表与 diff 体验优化：用「启动 / 重启 / 停用」按钮替代启用复选框（启动/停用沿用配置预览应用，重启通过 `prepare_site_restart` 重新生成配置并执行 `nginx -t`，不启停进程）；无域名显示实际 `ip:port`，列表隐藏 FastCGI 端口（仅新建/编辑页展示）；域名超过 21 位显示前 5 位加省略号，悬停 tooltip 显示完整域名；diff 窗口加宽并增加文件状态徽标、增删统计、双行号、等宽字体、增删底色与未变更上下文折叠（保留变更前后各 2 行） |
| 2026-12-15 | 站点配置采用启用清单（方案 B）：所有站点始终生成并保留 `config/nginx/sites/<id>.conf`；新增 `config/nginx/enabled.conf` 仅列出已启用站点 include，`nginx.conf` 受控块改为包含 `enabled.conf` 并自动迁移旧 `sites/*.conf` 块；启动/停用只切换 `enabled.conf` 与 `sites.json`，停用不再删除或改动站点 `.conf`，删除站点才清理 `.conf` 和日志目录；站点列表修复无域名时 `ip:port` 重复显示（无域名第二行只显示根目录） |
| 2026-12-15 | UI 导航调整：主侧栏「运行时」改名「环境」，环境页二级列表纳入全部运行时并按编程语言 / 数据库 / 网站分组；原「数据库」「网站」页保留各自二级列表；右侧仍展示版本信息（后续再按组件定制为配置页）；进入环境/数据库/网站默认仍分别显示第一个运行时 Python / MySQL / Nginx |
| 2026-12-15 | 站点列表根目录改为可点击：仅根目录部分响应点击并用资源管理器打开，监听地址保持纯文本；悬停显示手型光标、主题色背景与下划线，tooltip 提示“在资源管理器中打开”；目录不存在时通过消息条提示，不静默失败 |
| 2026-12-15 | 站点操作去掉 diff 预览与二次确认：新建/编辑保存、启动/重启/停用均直接生成并应用配置、执行 `nginx -t`，失败自动回滚；启停/重启失败弹窗展示错误详情，新建/编辑失败在表单内展示；仅删除保留确认。表单错误移到滚动区外固定展示；根目录 hover 改为主题色背景 + 前景色 + 下划线，提升深浅色主题下的可见性 |
| 2026-12-15 | 文档对齐阶段 A：README/PROJECT/scope/roadmap/架构/风险文档明确 Nginx 站点配置已进入范围、运行时仍不管理启停；旧“站点不在首期范围”的描述改为阶段 B/C 边界，并补充阶段 A 的 VM 验证清单 |
| 2026-12-15 | 实现 Nginx 站点运行层（阶段 B 首版）并收敛为全局单 Nginx 版本：`sites.json` 升级 schema 2，移除站点级 `nginxVersion`（v1 自动迁移），站点表单/列表/校验不再选择或出现 Nginx 版本，所有站点统一使用全局启用版本；新增 `devhub-core::site_runtime`（Windows Job Object + PID/可执行路径校验 + 进程树清理 + 端口占用检测）；每站点独立 `php-cgi.exe` 进程、持久化 FastCGI 端口、日志写 `logs/sites/<id>/php-cgi.log`；站点保存/启用/禁用/删除接入运行层并支持配置与运行状态失败回滚，最后一个站点禁用后自动停止 Nginx；「环境 → Nginx」切换全局版本时校验现有站点配置并事务切换运行中的 Nginx，失败回滚；全局 Nginx 版本被站点使用时禁止停用/卸载；用真实 Nginx 1.31.11/1.30.9 与 php-cgi 完成本地冒烟验证（版本切换后原站点保持可访问），VM 待验证 |
| 2026-12-15 | Nginx 站点页 UI 统一：顶部增加单条 Nginx 运行状态（当前全局版本、运行中/已停止/异常）与启动/重启/停止按钮；站点行只保留编辑、启用/禁用、删除，移除站点级启动/重启/停用与运行中标记；Nginx 启动前先启动所有启用 PHP 站点的 php-cgi，停止时先停 Nginx 再停 php-cgi，重启时确保池就绪后重启 Nginx；站点启用只更新配置并在 Nginx 运行时 reload，不自动冷启动 Nginx |
| 2026-12-15 | 主题语义色区分深浅色：`Palette` 增加 success/info/warning/danger，浅色主题使用更深的绿/蓝/琥珀/红色（如绿色 `#15803d`、蓝色 `#2563eb`），深色保持现有亮度；进度条、下载/状态标记、设置检测、Toast 与站点错误提示统一使用语义色 |
| 2026-12-15 | 实现 Tomcat 运行层（阶段 A 首版）：新增 `devhub-core::tomcat_runtime`；全局单 Tomcat 版本，跟随全局启用 Java 并在启动前做兼容性检查；启动 `catalina.bat run`（显式 `CATALINA_HOME`/`CATALINA_BASE`/`JAVA_HOME`/`JRE_HOME`），Job Object 托管进程树，异步等待 HTTP 端口监听；只读解析 `conf/server.xml` 的 HTTP/shutdown/connector 端口并检测占用；停止优先 `shutdown.bat`，超时终止进程树；控制台输出写 `<tomcat_root>\logs\devhub-console.log`；不修改 `server.xml`、不做应用部署/端口编辑；「网站 → Tomcat」顶部加运行状态、启动/重启/停止与打开 webapps/conf/logs，环境 → Tomcat 保持版本页；运行中禁止切换/停用/卸载当前 Tomcat 版本；用 Tomcat 9.0.125 + OpenJDK 8 完成本地冒烟验证（端口冲突、启动、HTTP 访问、停止），VM 待验证 |
| 2026-12-15 | 网站 → Nginx/Tomcat 页补充已安装版本下拉：Nginx 顶部下拉选择已安装 Nginx 版本并复用全局切换事务；Tomcat 顶部下拉选择已安装 Tomcat 版本与已安装 Java 版本（Java 下拉修改全局启用 Java，与「环境 → Java」共用状态），Tomcat 运行/启动中禁用下拉；网站 → Tomcat 不再显示版本文列表，仅保留顶部状态条；环境 → Tomcat 保持原版本列表页 |
| 2026-12-15 | 深色主题下拉对比度与退出确认：提高深色主题弹出层/下拉菜单（popover）、菜单悬停/选中项（accent）、次级按钮（secondary）与页面背景的明度差，浅色主题保持不变；关闭窗口（X / Alt+F4）时检测 Nginx / Tomcat 是否运行或启动中，若有则弹出退出确认框，列出运行中的服务并提供「取消」（留在应用）与「确定并退出」（先停止运行中的服务再退出）；暂不支持托盘化或退出后服务继续运行；退出提示文案去掉句号 |
| 2026-12-15 | 扩充 Temurin JDK 版本清单：新增非 LTS 的 JDK 27.0.1.1+4 / 26.0.2.1+1，以及 Java 8 历史补丁 8u502-b07 / 8u492-b09 / 8u482-b08，共 12 个 Java 版本；新增条目使用 gh-proxy（priority 10）+ 官方源（priority 20），已用 WSL 下载并核对官方 SHA-256 与大小；现有 LTS 11/17/21/25 与 8u514/8u512/8u504 保持不变；不补充 EOL 旧非 LTS（16/18–24）与 Java 6/7（Adoptium 无对应构建，Tomcat 5/6/7 在范围内统一使用 Java 8） |
| 2026-12-15 | 扩充 Python 版本清单：新增 stable 3.15.3；新增 legacy 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4（官方 embeddable 最终 Windows 二进制，官方 + TUNA）；新增 Python 2.7.18（官方 PSF NuGet 包 `python2`，`nuget-x64`，`stripPrefix: tools/`，NuGet 官方 + nuget.azure.cn；需 VC++ 2008 x64 运行库 MSVCR90.dll，smoke check 失败给出提示）；共 12 个 Python 版本（stable 5 + legacy 7）；解压逻辑忽略 NuGet 包元数据条目，Python 2 仅声明 `python` 命令（`python3` shim 提示当前版本不提供）；已用 WSL 下载核对新增安装包大小与 SHA-256；新增 Python 版本 VM 待验证 |
| 2026-12-15 | 补充 Python 国内镜像源：逐版本下载核对 BFSU、NJU、华为云、阿里云的 Python embeddable zip；BFSU/NJU 收录全部 11 个 Python 3 版本；华为云收录 9 个（3.12.10/3.11.9 字节不一致剔除）；阿里云只收录 3.5.4–3.10.11 legacy（3.11+ 的 `embed-amd64` 与 manifest 使用的 `embeddable-amd64` 字节不一致）；腾讯云 `/python/` 为空、网易 404、搜狐 403、浙大超时不稳定，均未收录；UI 来源显示增加 BFSU/NJU 标签 |
| 2026-12-15 | 下载管理显示下载峰值：`InstallJob` 增加 `peak_speed`，下载事件采样时记录全程最高速度；修复速度采样首帧/恢复下载时以初始偏移量或探测耗时误算速度的问题，阶段切换与换源时重置采样基线；已完成记录右侧显示「峰值 X /s」，缓存命中/无网络下载显示「—」；暂停后继续保留峰值 |
| 2026-12-16 | 扩充 Go 与 Node.js 版本及国内镜像：Go 新增 legacy 1.25.14 / 1.24.13 / 1.23.12 / 1.22.12 / 1.21.13 / 1.20.14（共 9 个版本，官方 + 阿里云 + 南京大学），保留已 VM 验证的 1.25.9；Node.js 新增 legacy LTS 20.20.2 / 18.20.8 / 16.20.2 / 14.21.3（共 7 个版本，LTS 仍为 26.15.0 / 24.24.0 / 22.24.0）；Node 新增腾讯云 / 南京大学 / npmmirror 镜像，26 与 legacy 另加华为云（24/22 华为云无文件）；已用 WSL 逐版本下载并验证 Go 全部 9 个版本在 NJU 的大小与 SHA-256（阿里云 Content-Length 一致）、Node 全部 7 个版本在 TUNA/腾讯云/NJU/npmmirror 及有文件版本的华为云逐字节一致；新增版本 VM 待验证 |
| 2026-12-16 | 统一下载源显示并修复下载管理重启丢失：在 `devhub-core::source` 建立唯一来源注册表（短名/机构/官网标志/主机解析），统一输出 `下载源：TUNA · 清华大学（host）`、`下载源：USTC · 中国科学技术大学（host）`、`官网：Go（go.dev）`、`本地缓存` 等格式，下载管理页、安装日志与 CLI 复用；定位下载管理历史丢失原因为 `InstallJob` 仅存在内存 BTreeMap，`config/downloads.json` 只是 `.part` 派生快照不保存已完成任务；新增 `config/download-history.json` 持久化任务历史（完成/失败/暂停与峰值、来源），启动时恢复并将上次运行中任务转为可继续的暂停任务，删除/清空同步落盘 |
| 2026-12-16 | UI 细节打磨批次：版本列表仅当前启用行左侧显示绿色竖条；下载管理页英文安装阶段翻译为中文、来源行弱化前缀/强调机构或运行时、已完成/失败记录显示完成时间与用时、失败任务提供「重试」按钮（不提供已完成任务打开目录，缓存禁用时压缩包会被清理）；抽取统一弹窗外壳（半透明遮罩 + 浮起对话框 + 内部滚动 + Esc 关闭/Enter 确认 + 弹窗打开时焦点不误触底层按钮），站点表单/删除/错误/退出确认/清理缓存确认统一接入；概览页增加指标图标、状态色条与可点击摘要卡；设置页路径等宽可换行可复制、状态徽标与清理缓存确认弹窗；日志页增加级别徽标/着色、错误行高亮、关键字搜索、最新在前/时间正序切换与匹配计数 |
| 2026-12-16 | UI 反馈修正：概览页颜色收敛为单一强调色（仅高负载使用危险色），删除与运行时重复的「已安装版本」摘要，摘要卡顺序改为运行时 → 站点 → 数据库 → 下载管理并支持跳转数据库页；弹窗移除 Esc/Enter 文案说明；站点表单按钮改为「保存」，成功提示移除「校验通过」；修复新建/编辑站点弹窗嵌套在网站页内导致的高度裁切/错位问题，弹窗提升到应用根层覆盖整个窗口并固定表单高度、内容区内部滚动，标题栏拖动改为根层全局鼠标跟踪并按窗口尺寸限制偏移 |
| 2026-12-16 | UI 微调：概览摘要卡运行时/站点/数据库/下载管理分别用蓝/绿/琥珀/中性色区分；取消弹窗拖动偏移的窗口尺寸硬限制（仅受单窗口边界裁切，小窗口下不再锁死拖动范围）；下载管理记录移除版本下方重复的「已完成」，将峰值/速度移动到右上角绿色状态徽标左侧并为徽标预留间距、左侧标题区自适应收缩，大峰值向左扩展不挤压状态徽标 |
| 2026-12-16 | UI 反馈修正：下载管理任务条删除底部文字删除按钮，改为右上角 `×` 图标；峰值/速度与状态徽标移到标题下方第二行（状态徽标保留右侧）；概览指标卡移除顶部色条，并统一详情行高度使 CPU/内存占用条底部对齐；弹窗顶部内边距并入可拖动标题区域，拖动标题栏上方空白区也可移动弹窗 |
| 2026-12-16 | 下载管理任务条布局调整：峰值/速度与状态徽标下移到来源行右侧，与左侧下载源同一水平高度对齐，状态徽标保留在最右并与峰值保持间距 |
| 2026-12-16 | Tomcat 运行层阶段 A 首版通过 VM 验证；下载管理任务右上角 `×` 绝对定位贴近卡片右上角，点击删除时写入「删除下载任务 #id：运行时 版本」日志；站点列表改为两行布局：首行站点名称单行省略+悬停完整名称与启用状态徽标，次行等宽 `IP:port`、域名省略+完整 tooltip、PHP/静态站点徽标、可点击根目录省略+完整路径 tooltip，名称过长不再挤压监听地址与 PHP 信息，右侧操作按钮固定不收缩 |
| 2026-12-16 | 站点列表细调：首行移除「已启用/已禁用」文字徽标，改为站点名称前的绿色/灰色小方块；次行地址列固定为最大 `ip:port` 长度（21 字符，如 `aaa.bbb.ccc.ddd:eeeee`），有域名优先显示域名、无域名显示 `ip:port`，超出按该长度截断并悬停显示完整内容；PHP 徽标去除 `PHP` 与版本号间空格（如 `PHP8.5.13`）；根目录过长省略并悬停显示完整路径 |
| 2026-12-16 | 站点列表对齐：PHP 版本/静态站点徽标固定宽度（96px），不再因文案长度变化挤占或错位右侧根目录路径 |
| 2026-12-16 | 反馈修正：移除日志页以外页面级「刷新」按钮，进入环境/数据库/网站/设置时侧栏导航自动刷新数据；修复删除下载任务后残留 `.part` 导致重启后作为可续传条目复现的问题：删除任务时同时记录待清理 `.part` 文件名、取消并清理对应文件与内存快照，若文件仍被占用则持久化到 `config/pending-partial-cleanup.txt`，启动加载数据前兜底清理并在快照中过滤；下载任务运行中不再显示「开始于」时间，完成/失败时间行只保留完成或失败时间，下载用时移到右下角峰值左侧 |
| 2026-12-16 | VM 验证结论：Nginx 站点运行层阶段 B 首版、Python 全版本（含 3.15.3 / 3.5–3.9 legacy / 2.7.18）、Go legacy 1.25.14 / 1.24–1.20、Node.js legacy 20/18/16/14、Java 27/26 与 8u502/8u492/8u482 均由项目所有者在 VM 实测通过；对应文档状态从「VM 待验证」更新为「已验证通过」；VC++ 检测语义明确为注册键 + System32 哨兵 DLL 双重只读检查，缺失给出微软官方下载链接 |
| 2026-12-16 | 首次 git 基线提交 `a605fbf`：仅追踪源码/manifest/Logo/文档与 `.cargo/config.toml`，排除 target、backups、DevHub.zip、二进制与日志；`.gitignore` 明确排除规则 |
| 2026-12-16 | Caddy 运行层阶段 A 首版（静态站点）：新增 `caddy_sites` 模块，独立数据模型 `config/caddy-sites.json` 与生成的 `config/caddy/Caddyfile`，不复用 Nginx 站点层；全局 `auto_https off` + 每站点显式 `http://` 地址；CLI 跨进程场景用 `caddy start --pidfile` / `caddy stop` / `caddy reload`（admin API）；端口任意但做占用检测，2019 保留给 admin；保存站点先 `caddy validate` 校验并失败回滚；CLI 命令 `devhub caddy-site list/add/edit/remove/enable/disable/start/reload/stop/status`；GUI 仅在「网站 → Caddy」版本页区域显示只读站点列表与状态按钮，编辑仍走 CLI，「环境 → Caddy」不动；本阶段不做 PHP、HTTPS、reverse_proxy、应用部署 |
| 2026-12-16 | 修复 Caddy 启动后立即退出：CLI 场景误用 `spawn_managed`，其 `ManagedProcess` 在函数返回时 drop，`JobHandle` 的 `KILL_ON_JOB_CLOSE` 随即杀死刚启动的 Caddy，导致 2019 无监听、reload/stop 报连接拒绝；改用官方 `caddy start --pidfile` 后台命令；所有 `caddy validate/reload/stop` 与 `tasklist` 调用统一加 `CREATE_NO_WINDOW` 消除黑窗口；stop 在未运行时幂等返回、reload 在未运行时给出明确提示 |
| 2026-12-16 | 修复 Caddy 启动阻塞：`caddy start` 会把 stdout/stderr 管道交给 `caddy run` 子进程且不关闭，`Command::output()` 等管道 EOF 永久挂起；修复分两条路径：① GUI 改回 `CaddyRuntime` 内存句柄（`spawn_managed`，`AppView` 新增 `caddy_runtime` 字段），状态读 `runtime.status()`；② CLI 直接 `spawn` `caddy run --pidfile`，stdout/stderr 重定向到 `caddy/devhub.log`（不建管道、不等待），加 `CREATE_NO_WINDOW \\| CREATE_NEW_PROCESS_GROUP`，启动后轮询 pidfile 确认就绪，失败读日志尾部报错 |
| 2026-12-16 | Caddy 代码审计修复：① disabled 站点不再生成 live block（此前 `# disabled` 只是注释，停用站点仍被服务）；② `index` 生成真实 `file_server { index ... }` 子指令；③ 端口冲突检查覆盖 disabled 站点并按 Nginx 规则区分独占/共享（无域名独占端口、有域名可共享但域名不同）；④ 多域名站点为每个域名生成地址；⑤ CLI 改配置后按 `cli_status` 判断运行态并 `cli_reload`；⑥ admin 端口冲突时提示「命令行已启动，先 devhub caddy-site stop」；⑦ 站点 id 改为时间戳混合生成（对齐 Nginx）；⑧ GUI 状态合并内存句柄与 CLI pidfile 两个来源；测试断言同步修正并新增 3 个用例 |
| 2026-12-16 | Caddy 网站页 GUI 对齐 Nginx/Tomcat 风格：加运行时 header（Logo + 标题）、全局版本下拉（运行中禁用，切换走 `use_caddy`）、启动/重启/停止按钮（重启=先停后启）、打开配置目录与日志；站点列表结构化展示 |
| 2026-12-17 | Caddy 进程状态统一：status 以 pidfile 为唯一状态源（GUI 与 CLI 启动都写 `--pidfile`），GUI/CLI 互相可见；停止统一走 admin API `caddy stop`（跨进程），内存句柄兜底 terminate；重载统一走 `caddy reload`；Nginx 站点页状态条上移到站点标题上方；Caddy 站点根目录可点击打开资源管理器 |
| 2026-12-17 | Caddy PHP 支持（方向 1）：`CaddySite` 增加 `php` 字段（enabled/version/fastcgi_address/fastcgi_port）；Caddy 专用 FastCGI 端口段 **9101–9300**（与 Nginx 的 9000–9100 错开，不共享 php-cgi 池）；生成 `php_fastcgi 127.0.0.1:<port>` 指令；CaddyRuntime 增加按站点 php-cgi 进程池（复用 spawn_managed/wait_php_ready），start 先起 php-cgi 后起 Caddy、stop 先停 Caddy 后停 php-cgi、reload 前 reconcile；CLI 以 `php-cgi.json` 记录 pid 管理跨进程 php-cgi，`caddy-site add/edit --php <ver>` / `--no-php`；GUI 表单增加 PHP 复选框、PHP 版本下拉与 FastCGI 端口展示 |
| 2026-12-17 | 日志目录统一：Nginx 站点日志 `logs/nginx/<site-id>/access.log`/`error.log`；php-cgi 日志 `logs/phpcgi/<port>/php-cgi.log`（不再按站点分，按端口分）；Caddy 站点日志 `logs/caddy/<site-id>/access.log`/`error.log`（Caddyfile 生成 `log` + `log errors` 指令，带 roll_size/roll_keep）；Caddy GUI 站点行增加 PHP 版本/静态站点徽标（对齐 Nginx）；Nginx 站点表单去掉日志路径展示 |

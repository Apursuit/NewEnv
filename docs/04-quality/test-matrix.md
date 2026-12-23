# 测试矩阵

按变更选用例。编号用于追溯，表中预期不代表已通过。实际数据库验收见 [MySQL](../03-ux/mysql.md) 和 [MariaDB](../03-ux/mariadb.md)。

| 改动 | 优先回归 |
| --- | --- |
| 安装包、下载、缓存 | 3.1 安装、3.5 来源与网络、3.6 校验与安全 |
| 全局选择、环境变量 | 3.2 切换、3.3 卸载、3.4 PATH 与 shim |
| 状态文件、安装位置 | 3.7 状态与恢复、3.8 磁盘与路径 |
| 界面或服务 | 3.9 UI，另查 [Nginx 配置](phase-a-vm-checklist.md)、[Nginx 运行](phase-b-vm-checklist.md)、[Tomcat](tomcat-vm-checklist.md) |

## 1. 测试原则

1. **以干净环境为准**：发布验收必须在干净 Windows 虚拟机快照上进行。
2. **普通用户**：不使用管理员账户，不触发 UAC。
3. **真实来源 + 故障注入**：既要测真实官方/镜像下载，也要测超时、断网、校验失败等异常。
4. **可重复**：每条用例有前置条件、步骤、预期结果；失败可定位到阶段和来源。
5. **不破坏已有安装**：异常用例必须验证“已有版本仍可用”。

## 2. 环境矩阵

### 2.1 系统环境

| 编号 | 系统 | 架构 | 用途 |
|---|---|---|---|
| E-01 | Windows 11 24H2 | x64 | 主验收环境 |
| E-02 | Windows 11 23H2 | x64 | 兼容性 |
| E-03 | Windows 10 22H2 | x64 | 最低支持版本 |
| E-04 | Windows 11 + 中文语言 + 125% DPI | x64 | 中文/缩放 |
| E-05 | Windows 11 + 无网络/受限网络 | x64 | 离线与镜像回退 |

ARM64 首期不支持，只验证“明确拒绝”的提示。

### 2.2 前置状态

| 编号 | 状态 |
|---|---|
| P-01 | 全新系统，未安装 NewEnv，无相关 PATH；安装类用例先通过安装器安装并首次打开 GUI 自动初始化，或执行 `newenv init` |
| P-02 | 已安装 NewEnv，PATH 已配置 |
| P-03 | 已安装同运行时两个版本 |
| P-04 | 存在 Windows Store Python 别名 |
| P-05 | 用户或系统 PATH 中已有其他 PHP/Python/Go/Java |
| P-06 | 下载缓存中有完整/损坏文件 |
| P-07 | 安装器中选择自定义安装目录（如 `D:\NewEnv`） |
| P-08 | 选择的安装根目录已存在且包含无关文件 |
| P-09 | 安装根目录位于受保护目录/网络盘/可移动盘/光盘/未就绪盘符/盘符根 |
| P-10 | 已安装至少一个版本，但没有 active 版本；PATH 已配置 |
| P-11 | 用户级 `JAVA_HOME` 已指向其他 JDK；系统级 `JAVA_HOME` 可能另行存在 |

### 2.3 开发环境

- Rust `stable-x86_64-pc-windows-gnu`（项目约束，不使用 MSVC）；
- GPUI Kit 0.13.0 锁定；
- 测试构建通过 `cargo test` / `cargo run -p newenv-cli`（M1 后）；
- 产品运行不依赖开发工具链。

## 3. 功能用例

> 优先级：P0 = 发布阻断；P1 = 首期应通过；P2 = 可延后。

### 3.1 安装

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-INSTALL-PHP-01 | P-01 | 安装 PHP 8.4.28 NTS x64（当前 manifest） | 下载、校验、解压、记录成功；状态为“已安装未激活”；`<install_root>\bin\php.exe -v` 返回未激活提示 | P0 |
| T-INSTALL-PHP-02 | P-02 | 安装 PHP 另一个 minor | 两版本共存；目录/记录正确；新版本未激活；active 不变 | P0 |
| T-INSTALL-PHP-LEGACY-01 | P-01 | 分批安装 PHP 5.5.38 / 5.6.40 / 7.0.33 / 7.1.33 / 7.2.34 / 7.3.33 / 7.4.33 / 8.0.30 / 8.1.34 / 8.2.36 / 8.3.37 | 提示 legacy/EOL；5.5/5.6 需要 VC11（`msvcr110.dll`），7.0/7.1 需要 VC14，7.2+ 需要 VC15+；缺少运行库时 smoke check 失败并回滚；不静默安装运行库 | P1 |
| T-INSTALL-PY-01 | P-01 | 安装 Python 3.11.9 / 3.12.10 / 3.13.17 / 3.14.11 / 3.15.3 `standalone-x64` | 经 gh-proxy、npmmirror、NJU/LZU（3.13.17 及更新版本）或官方 GitHub 下载 `tar.gz`，校验 SHA-256 与大小；安全解压 `python/`；smoke check `python -V`、`python -m pip --version`、`python -m venv --help` 通过；`commands` 包含 `python`、`python3`、`pip`、`pip3`；启用后 `pip --version`、`python -m venv <dir>` 正常；5 个版本可共存，列表按 3.15 > 3.14 > 3.13 > 3.12 > 3.11 排序 | P0 |
| T-INSTALL-PY-02 | P-02 | 确认 Python 3 清单不再提供已移除版本与 embeddable 变体 | 清单只包含 3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9 的 `standalone-x64` 与 2.7.18 的 `nuget-x64`；3.10.11 及更早 Python 3 与 `embeddable-x64` 不可安装 | P1 |
| T-INSTALL-PY-03 | P-02 | 安装 Python 2.7.18（`nuget-x64`，legacy） | 通过 NuGet 官方或 nuget.azure.cn 下载 `python2.2.7.18.nupkg` 并校验 SHA-256；解压时忽略包元数据并只提取 `tools/`；安装成功并提示 legacy/EOL；缺少 MSVCR90.dll 时 smoke check 失败并提示安装 VC++ 2008 x64 运行库；`commands` 包含 `python`、`pip`，不包含 `python3`/`pip3`；需要安装 VC++ 2008 x64 运行库 | P0 |
| T-INSTALL-PY-04 | P-02 | 安装 Python 2.7.18 后执行 `pip --version` 与 `python -m pip --version` | 包含旧版 pip（19.2.3），`pip` shim 通过 `python -m pip` 运行；不提供标准库 `venv`；`pip3` 提示当前版本不提供该命令 | P1 |
| T-INSTALL-PY-05 | P-01 | 安装 standalone Python 后执行 `pip install pytest`（或 `black`）并运行命令 | `pip`/`pip3` 通过当前 active 的 `python -m pip` 执行；安装包进入当前版本 `Lib/site-packages`；pip 结束后自动刷新并在 `bin` 生成 `pytest.exe` 等动态 shim；新终端可直接运行命令；配置写入 `config/python-script-shims.json` | P1 |
| T-SHIM-07 | P-03 | 安装/切换/卸载含第三方 `Scripts\*.exe` 的 Python 版本，并通过 pip 安装/卸载包后检查 | 动态 shim 为所有已安装 Python 版本 `Scripts` 中 `.exe` 的并集；执行时解析 active 版本，active 无该命令时给出明确错误；不覆盖 `python`/`pip` 等静态命令及用户已有文件；删除包或 Python 版本后 shim 被清理；只处理 `.exe`，不处理 `.cmd`/`.bat` 与项目 `.venv` | P1 |
| T-INSTALL-MAVEN-01 | P-01 | 在「环境 → 开发工具 → Maven」安装 3.10.3 / 3.9.16 / 3.9.15 / 3.9.13 / 3.8.8 | 从国内镜像（阿里云/腾讯云/华为云/TUNA/NJU/BFSU）或 Apache 官方下载 zip，校验 SHA-256 与大小，安全解压并验证 `bin\mvn.cmd` 与 `lib\*.jar`；生成 `mvn.exe` shim；未启用 Java 时启用/执行给出明确提示；启用 Java 8+ 后 `mvn -v` 正常；卸载最后一个版本清理 shim | P0 |
| T-INSTALL-COMPOSER-01 | P-02 | 在「环境 → 开发工具 → Composer」安装 2.11.4 / 2.9.8 / 2.2.9 等版本 | 从 gh-proxy、getcomposer.org 官方或腾讯云（2.11.4）下载，缓存文件按版本命名且校验 SHA-256；安装目录包含 `composer.phar`；生成 `composer.exe` shim；未启用 PHP 时启用/执行给出明确提示；启用 PHP 后 `composer --version` 正常；2.2.9 可作为 legacy 版本识别并用于旧 PHP | P0 |
| T-MIRROR-01 | P-02 | 在「设置 → 包管理器加速」依次为 pip/npm/Maven/Composer 选择不同国内预设，再关闭镜像 | 生成/更新 `config/mirrors.json` 与 `config/mirrors/{pip.ini,npmrc,maven-settings.xml,composer/config.json}`；通过 NewEnv 运行 `pip`、`npm`、`mvn`、`composer` 时分别注入 PIP_INDEX_URL、npm_config_registry、`-s` 与独立 COMPOSER_HOME；关闭后移除生成文件并恢复官方源；用户已有 pip/npm 配置和 Composer 认证不因镜像文件被永久覆盖 | P1 |
| T-INSTALL-GO-01 | P-01 | 安装 Go 1.27.5 amd64 | 安装成功，状态为“已安装未激活”；`<install_root>\bin\go.exe version` 返回未激活提示 | P0 |
| T-INSTALL-GO-02 | P-02 | 再安装 Go 1.26.12、legacy 1.25.14 / 1.25.9 / 1.24.13 / 1.23.12 / 1.22.12 / 1.21.13 / 1.20.14 | 所有版本共存；新版本未激活；active 不变；legacy 提示 EOL；官方/阿里云/南京大学镜像可用，NJU 下载校验 SHA-256 与官方 JSON 一致 | P0 |
| T-SWITCH-GO-01 | P-03 | 依次激活 Go 1.27.5 → 1.26.12 → 1.25.14 → 1.25.9 → 1.24.13 → 1.20.14 | `go version` 与 `gofmt` 随 active 变化；`GOROOT` 指向对应版本目录；shim 不重复创建 | P0 |
| T-INSTALL-JAVA-01 | P-01 / P-11 | 安装 Temurin JDK 11.0.33.1+1 x64 | 下载、校验、解压、`java -version` / `javac -version` smoke check 成功；状态为“已安装未激活”；不自动改 `JAVA_HOME` | P0 |
| T-INSTALL-JAVA-02 | P-02 | 再安装 Temurin JDK 17.0.21.1+2、21.0.13.1+2 与 25.0.5.1+2 | 四个 Java 版本共存；新版本未激活；active 不变；TUNA / LZU / NJU 镜像与官方源均可用（8/11/17/21/25 最新版四镜像全量 SHA-256 校验一致） | P0 |
| T-INSTALL-JAVA-03 | P-02 | 安装 Temurin JDK 8u514-b01 / 8u512-b09 / 8u504-b01 / 8u502-b07 / 8u492-b09 / 8u482-b08 | 安装成功；状态为“已安装未激活”；`commands` 只包含实际存在的 18 个命令；8u514 可走 TUNA / LZU / NJU / USTC 镜像；8u512–8u482 镜像站未收录，通过 gh-proxy 源（可回退官方源）安装并校验 SHA-256 | P0 |
| T-INSTALL-JAVA-04 | P-02 | 安装 Temurin JDK 26.0.2.1+1 与 27.0.1.1+4 | 安装成功；状态为“已安装未激活”；镜像站无 26/27 目录，通过 gh-proxy 源（可回退官方源）下载并校验 SHA-256；版本列表按 27 > 26 > 25 > 21 > 17 > 11 > 8u 排序 | P0 |
| T-INSTALL-NGINX-01 | P-01 | 安装 Nginx 17 个版本（1.31.11、1.30.9、1.28.3–1.0.15） | 下载、校验、解压、`nginx -v` smoke check 成功；状态为“已安装未激活”；官方源与华为云源均可用 | P0 |
| T-INSTALL-MARIADB-01 | P-01 | 安装 MariaDB 5 个版本（12.3.4、11.8.10、11.4.14、10.11.20、10.6.28） | 下载、校验、解压、`mariadb --version` smoke check 成功；状态为“已安装未激活”；官方源与阿里云源均可用；不生成 `data\` | P0 |
| T-INSTALL-POSTGRES-01 | P-01 | 安装 PostgreSQL 5 个版本（17.10、17.9、17.8、16.11、15.15） | 下载、校验、解压、`psql --version` smoke check 成功；状态为“已安装未激活”；单源 EDB；不生成 `data\` | P0 |
| T-PG-01 | P-01 | 五个版本分别首次启动、重启、停止，切换后再切回 | 独立数据目录，原库和密码保留，退出确认后无残留服务 |
| T-PG-02 | P-01 | 创建用户、指定所有者建库、改密后点击复制、删除有依赖的用户 | 所有者正确，复制新值，有依赖时拒删，删库后可删用户 |
| T-PG-03 | P-01 | 占用 5432、修改端口和监听地址、恢复本机监听 | 只提示端口占用，重启生效，保留手写认证规则 |
| T-PG-04 | P-01 | 在副本中移走配置或换错版本，尝试启动 | 提示异常，保留已有数据 |
| T-CONCURRENT-STATE-01 | P-01 | 同时安装两个运行时并在完成后立刻启用/删除其中任一版本 | `state.json` 中 `installed` 与 `active` 条目完整，无互相覆盖；重启应用后状态一致 |
| T-INSTALL-LLVMMINGW-01 | P-01 | 安装 LLVM MinGW 6 个版本（20261202 / 20261117 / 20261104 / 20261020 / 20261006 / 20260602） | 下载、SHA-256 校验、解压、`clang --version` smoke check 成功；状态为“已安装未激活”；走 gh-proxy 代理源（priority 10），代理失败时回退官方；不生成内部 `clang-23.exe` 与交叉前缀工具 shim |
| T-SOURCE-PROXY-01 | P-01 | 人为把代理源改为不可用地址，观察回退 | 自动回退到官方源完成下载；界面显示实际使用来源；校验仍以官方 digest 为准，失败则安装中止并报 `checksum error` |
| T-CONFLICT-MYSQL-01 | P-01 | 同时安装 MariaDB 与 MySQL 并都激活，执行 `mysql --version`、`mysqldump --version` | 三个共用命令指向 MySQL（归属表优先级）；`mariadb --version` 指向 MariaDB；行为可预测且与文档一致 |
| T-CONFLICT-MYSQL-02 | P-01 | 只装 MariaDB 并激活，执行 `mysql --version`、`mysqldump --version` | 指向 MariaDB；`bin` 内存在 `mariadb` / `mysql` / `mysqldump` / `mysqladmin` 四个 shim |
| T-CONFLICT-MYSQL-03 | P-01 | 先装 MySQL 并激活，再装 MariaDB，然后卸载 MariaDB 全部版本 | 卸载后 `mysql` / `mysqldump` / `mysqladmin` 三个 shim **仍存在**且仍指向 MySQL；`mariadb` shim 被删除 |
| T-DLL-LLVMMINGW-01 | P-01 | 激活 llvm-mingw 后编译一个 hello.cpp（不加 `-static`），在桌面双击运行 | 编译出的 exe 无需任何 PATH 编辑即可运行；`NewEnv\bin` 中出现 `libc++.dll` / `libunwind.dll` / `libwinpthread-1.dll`；**不出现** `libLLVM-*.dll`、`libclang-cpp.dll`、`liblldb.dll` |
| T-DLL-LLVMMINGW-02 | P-01 | 装两个 llvm-mingw 版本并来回切换，检查 `NewEnv\bin` 的 DLL | 每次切换后 DLL 集合与当前 active 版本一致，无旧版本残留；`clang++ hello.cpp` 仍可编译运行 |
| T-DLL-LLVMMINGW-03 | P-01 | 卸载全部 llvm-mingw 版本 | `NewEnv\bin` 中投放过的那批 DLL 被清除；用户自行放入的其他文件保留 |
| T-DOWNLOAD-RESUME-01 | P-01 | 下载中强制关闭应用，重新打开进入下载管理页 | 该任务从 `config/download-history.json` 恢复为「已暂停（上次退出时未完成）」，显示已下载字节与百分比，点「继续」后从 `.part` 断点续传；若没有任务历史则仍以「可续传」条目出现；不出现重复记录 |
| T-DOWNLOAD-RESUME-02 | P-01 | 手动删除 `cache/downloads` 下的 `.part` 文件后重启 | 下载管理页对应「可续传」条目消失，说明快照不残留；已有任务历史仍按任务记录显示，继续时从零重新下载 |
| T-DOWNLOAD-RESUME-03 | P-01 | 断点记录上点「继续」 | 断点行立即消失、只保留任务行；不出现同一版本的两条记录 |
| T-DOWNLOAD-HISTORY-01 | P-01 | 完成一次下载、制造一次失败/暂停后关闭并重启应用，再打开下载管理页；随后删除单条记录并清空全部记录后再次重启；另在运行中/暂停任务上点击 `×` 删除后立即关闭并重启 | 重启后保留已完成/失败/暂停记录、下载峰值、来源、完成时间与用时；上次运行中的任务恢复为暂停（显示“上次退出时未完成”）可继续；删除/清空后重启不再出现对应记录，已删除任务的 `.part` 一并清理、不会作为可续传条目重新出现；`config/download-history.json` 与界面一致，删除运行中任务会写入待清理记录并在启动时兜底清理残留 `.part` |
| T-DOWNLOAD-PAUSE-01 | P-01 | 多源版本下载中点击「暂停」 | 状态立即变为「已暂停」；来源不再逐个跳转；日志无连续 `falling back to` |
| T-DEACTIVATE-01 | P-01 | 只装一个 PHP 版本并启用，再点击对勾停用 | 状态变为未激活；`php -v` 提示「installed but not active」而非 command not found；再点一次可恢复启用 |
| T-DEACTIVATE-02 | P-01 | llvm-mingw 启用后停用 | `NewEnv\bin` 中投放的运行时 DLL 被清除；shim 仍保留；重新启用后 DLL 恢复 |
| T-DEACTIVATE-03 | P-03 | Java 启用后停用（含原有 `JAVA_HOME` 备份与外部修改两种前置） | 停用后 `JAVA_HOME` 恢复备份值或删除；若被外部修改则保持不动；`java -version` 提示未启用；重新启用后重新接管 |
| T-SWITCH-LLVMMINGW-01 | P-02 | 依次激活 20261117 → 20261202，编译 helloworld.c | `clang --version` 与 `gcc --version` 随版本变化；`clang -v -c` 的 resource-dir 指向 active 版本目录；九个 shim 全部可用；不设 CPATH/LIBRARY_PATH 即可编译运行 |
| T-UI-JOB-ROW-01 | P-02 | 在同一运行时页连续点两个不同版本的安装，打开下载管理页 | 两个进度条同时更新；被下载的两个版本行禁用，其余版本行安装/启用/删除按钮可用；切到其它运行时页按钮全部可用 |
| T-UI-JOB-ROW-02 | P-02 | 暂停其中一个任务，返回版本页与下载管理页 | 版本页该行显示“已暂停”且进度条变灰；下载管理页该条左侧色条为黄色、状态文字同色，各条记录边框清晰可区分 |
| T-UI-JOB-ROW-03 | P-02 | 完成一次网络下载（含暂停后继续），查看下载管理页已完成记录；再安装一次命中本地缓存的版本；点击任意任务右上角 `×` 图标并查看应用日志 | 任务条右上角贴近卡片边角显示 `×` 删除图标（类似窗口关闭按钮位置），底部不再有「删除」文字按钮，点击 `×` 删除该条任务及对应 `.part` 并在应用日志写入「删除下载任务 #id：运行时 版本」；下载峰值/当前速度与绿色状态徽标位于底部来源行右侧，与左侧下载源同一水平高度并保持间距，已完成/失败任务的下载用时显示在峰值左侧；峰值较大（如 100 MB/s）时向左占用空间，不向右挤压状态徽标；版本下方不再重复显示「已完成」；运行中任务不显示「开始于」时间；暂停/继续后峰值保留不重置；纯缓存命中无网络下载时显示「—」，不把本地校验速度误记为下载峰值 |
| T-UI-JOB-ROW-04 | P-02 | 分别使用 TUNA/USTC 镜像下载与官方源下载（如 PowerShell 下载 Node/Go），查看下载管理页与安装日志 | 镜像显示 `下载源：TUNA · 清华大学（mirrors.tuna.tsinghua.edu.cn）`、`下载源：USTC · 中国科学技术大学（mirrors.ustc.edu.cn）` 等统一格式；官方源显示 `官网：Go（go.dev）`、`官网：PHP（downloads.php.net）`；缓存显示“本地缓存”；下载管理页中 `下载源：`/`官网：` 前缀与括号域名弱化、机构或运行时名称加粗强调，日志/CLI 仍为统一纯文本且不显示完整 URL |
| T-UI-JOB-ROW-05 | P-02 | 制造一次下载失败，在下载管理页观察失败记录并点击「重试」；再查看已完成/失败/暂停记录的时间行与阶段文字 | 失败记录右侧仅出现「重试」按钮（不提供已完成任务的打开目录）；点击重试后同一条任务重新进入运行中并可从 `.part` 续传；已完成/失败行显示完成或失败时间，下载用时显示在底部峰值左侧，暂停行显示已用时间，历史记录保留峰值速度与来源；核心英文阶段（extracting/verifying/checksum/falling back 等）在下载管理页显示为中文，不出现英文阶段原文 |
| T-UI-JOB-ROW-06 | P-02 | 从环境页下载一个新版本并停留在下载管理页；下载完成后点击该已完成任务行的「启用」；再观察同一任务行、环境页对应版本行与消息条；随后卸载该版本并重启应用查看历史任务 | 下载完成不会自动启用；已完成且仍安装、未启用的任务行显示「启用」，点击后直接启用为对应运行时的全局版本（不额外弹确认、不跳转环境页），任务行变为禁用的「已启用」，环境页对应版本显示已启用，消息条提示已启用及对应运行时/版本；重启后任务行仍为「已启用」；卸载后历史任务行不再显示「启用」；已启用版本的管理操作（例如运行中的 Tomcat/Java、数据库、Nginx 站点校验）与环境页保持一致，受拦截时显示相同提示 |
| T-UI-LIBS-01 | P-02 | 打开设置页查看运行库区块；VM 已装 2013 但注册表键缺失时应显示“已安装”；删除某哨兵 DLL 模拟缺失，点“打开下载页”；将 2015–2026 运行库替换为 14.40 旧版模拟过期，点“重新检测” | 以 System32 DLL 为判据，注册表缺失不误报；2015–2026 版本低于 14.51 时显示“版本过旧”和“更新运行库”，不误报“已安装”；按钮打开微软官方页面/最新 v14 直链；恢复后点“重新检测”变“已安装”；NewEnv 自身不触发安装或提权 |
| T-INSTALL-NODEJS-01 | P-01 | 安装 Node.js 3 个 LTS（26.15.0、24.24.0、22.24.0）与 legacy（20.20.2、18.20.8、16.20.2、14.21.3） | 下载、校验、解压、`node --version` smoke check 成功；状态为“已安装未激活”，legacy 提示 EOL；官方与 TUNA/腾讯云/南京大学/npmmirror 均可用，26 与 legacy 另有华为云（24/22 无华为云）；不生成全局 `npmrc` | P0 |
| T-INSTALL-CANCEL-01 | P-01 | 下载中取消 | 无半安装状态；已有版本不受影响 | P0 |
| T-INSTALL-CANCEL-02 | P-01 | 解压中取消 | 临时目录清理；无安装记录 | P1 |
| T-INSTALL-ROOT-01 | P-01 | 运行安装器接受默认目录 `%LOCALAPPDATA%\NewEnv`，默认勾选任务，首次打开 GUI | 安装目录含 `newenv-app.exe`、`newenv.exe`、`newenv.ico`、`LICENSE`、`THIRD-PARTY-NOTICES.txt`、`licenses\` 和卸载器，不含运行时；首启自动创建 `bin`（含 `newenv.exe`）、`versions/cache/config/logs`，`bootstrap.json` 位于该目录且 `installRoot` 正确；默认加入 PATH，标记文件被删除 | P0 |
| T-INSTALL-ROOT-02 | P-07 | 安装器选择自定义目录 `D:\NewEnv`（含取消 PATH/桌面快捷方式场景），首次打开 GUI | 程序与开发环境同目录；`bootstrap.json` 位于 `D:\NewEnv`；取消勾选时不加 PATH、不建桌面快捷方式；未激活 shim 返回 `NotActive`；重启后仍使用该目录 | P0 |
| T-INSTALL-ROOT-03 | P-09 | 安装器选择受保护目录/网络盘/可移动盘/光盘/未就绪盘符/盘符根 | 安装器拒绝并说明原因；不创建半安装 | P0 |
| T-INSTALL-ROOT-04 | P-08 | 安装器选择含无关文件的非空目录 | 拒绝使用并提示选择空目录；不覆盖已有文件 | P1 |
| T-INSTALL-ROOT-05 | P-02 | 删除/损坏 `bootstrap.json` | 缺失时 GUI 自动重新初始化当前安装目录；损坏时报错不静默覆盖 | P1 |
| T-INSTALL-ROOT-06 | P-08 | 安装器选择含 `bin`/`config` 等 NewEnv 同名项且无状态的目录 | 拒绝使用；不创建半安装；提示选择空目录 | P0 |
| T-INSTALLER-01 | P-01 | 运行 `scripts\package.ps1` 后执行默认安装、首次启动、图形确认卸载；并尝试静默卸载 | 产出 `dist\NewEnv_x64_setup.exe`；默认任务（PATH、桌面快捷方式）生效；卸载器提示数据将永久删除并要求确认，拒绝静默卸载；图形确认后先移除 PATH/恢复 `JAVA_HOME` 接管记录，再删除整个安装目录、快捷方式和卸载登记 | P0 |
| T-INSTALLER-02 | P-01 | 安装器勾选加入 PATH 并在测试环境配置 `JAVA_HOME` 接管记录后卸载 | 只移除 NewEnv 添加的 PATH 条目；`JAVA_HOME` 当前值仍为 NewEnv 写入值时恢复原值，外部修改后保持不动 | P0 |

### 3.2 切换

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-SWITCH-01 | P-10 | 激活已安装版本 | 同一终端再次执行 shim 命令即指向新版本；状态变为已激活 | P0 |
| T-SWITCH-02 | P-03 | 切换后重启 NewEnv | active 保持 | P0 |
| T-SWITCH-03 | P-03 | 已打开终端观察并再次执行 shim 命令 | 已运行进程保持旧版本；同一终端下次执行的 shim 命令指向新版本；界面仅提示“已启用 X Y”，不提示新开终端 | P1 |
| T-SWITCH-04 | P-01 | 激活未安装版本（构造） | 拒绝并提示先安装 | P1 |
| T-SWITCH-05 | P-10 | 未激活时运行命令 | 返回 `NotActive`，提示运行 `newenv use` 或选择版本 | P0 |
| T-SWITCH-JAVA-01 | P-03 | 依次激活 Java 8u482 → 8u492 → 8u502 → 8u504 → 8u512 → 8u514 → 11 → 17 → 21 → 25 → 26 → 27 | `java -version` / `javac -version` 随版本变化；`JAVA_HOME` 指向对应 JDK 根目录；shim 不重复创建 | P0 |
| T-SWITCH-PY-01 | P-03 | 依次激活 Python 2.7.18 → 3.11.9 → 3.15.3 | `python -V` 随版本变化；Python 3 时 `python3 -V` 与 `python -V` 一致；Python 2.7.18 时 `python3` shim 提示当前版本不提供该命令；shim 不重复创建 | P0 |
| T-SWITCH-JAVA-02 | P-11 | 已有外部 `JAVA_HOME` 时启用 Java | CLI 提示并备份原值；UI 不额外提示；`java -version` 立即指向 NewEnv JDK；新终端 `JAVA_HOME` 指向 NewEnv JDK；再次切换不覆盖首次备份 | P0 |
| T-SWITCH-NGINX-01 | P-03 | 依次激活 Nginx 1.30.9 → 1.31.11 | `nginx -v` 随版本变化；shim 不重复创建 | P0 |
| T-MARIA-01 | P-03 | 停止 10.6.28 后切换到 11.4.14，启动并切回 | 各版本数据独立，切换不迁移（用户 VM 已验证） | 待定 |
| T-MARIA-02 | P-03 | 修改一个版本的端口和用户密码，再切换版本 | 各自保留配置和凭据（待专项验证） | 待定 |
| T-MARIA-03 | P-02 | 停止、卸载并重装同一版本 | 保留数据，原账号可连接（待专项验证） | 待定 |
| T-SWITCH-MARIADB-01 | P-03 | 依次激活 MariaDB 11.8.10 → 12.3.4 | `mariadb --version` 随版本变化；`mysql` shim 同时指向新版本；服务端不产生 shim | P0 |
| T-SWITCH-POSTGRES-01 | P-03 | 依次激活 PostgreSQL 17.9 → 17.10 | `psql --version` 随版本变化；`pg_dump` shim 同时指向新版本；服务端不产生 shim | P0 |
| T-SWITCH-NODEJS-01 | P-03 | 依次激活 Node.js 14.21.3 → 16.20.2 → 18.20.8 → 20.20.2 → 22.24.0 → 24.24.0 → 26.15.0 | `node -v` / `npm -v` / `npx -v` 三组输出同步变化；`npm.exe` / `npx.exe` 由同目录 `node.exe` 执行 JS 入口；不产生 `.cmd` | P0 |

### 3.3 卸载

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-UNINSTALL-01 | P-03 | 卸载非活动版本 | 目录/记录清理；其他版本可用 | P0 |
| T-UNINSTALL-02 | P-03 | 卸载活动版本，选择替代版本 | active 指向替代版本；不产生悬空 active | P0 |
| T-UNINSTALL-03 | P-02 | 占用 `php.exe` 后卸载 | 提示占用；不强制删除；记录不变 | P0 |
| T-UNINSTALL-04 | P-02 | 卸载后检查 shim | 同运行时仍有版本则保留 shim；最后一个版本卸载后移除；其他运行时 shim 正常 | P1 |
| T-UNINSTALL-05 | P-03 | 卸载活动版本，选择“卸载并停用” | active 清空；不自动选择其他版本；其余版本仍可手动激活 | P0 |
| T-UNINSTALL-JAVA-01 | P-11 | 激活 Java 后在外部修改 `JAVA_HOME`，再卸载该版本 | 不覆盖外部值；提示“未改动”；其他 Java 版本不受影响 | P0 |
| T-UNINSTALL-JAVA-02 | P-03 | 卸载最后一个 Java 版本 | 若 `JAVA_HOME` 仍指向被移除 JDK，恢复备份或删除；21 个 Java shim 移除；`envOwnership.JAVA_HOME` 清除 | P0 |
| T-UNINSTALL-NGINX-01 | P-02 | 卸载 Nginx 非活动/活动版本 | 目录、记录清理；最后一个版本移除 shim；进程占用时提示且不强制删除 | P0 |
| T-UNINSTALL-MARIADB-01 | P-02 | 卸载 MariaDB 非活动/活动版本 | 目录、记录清理；最后一个版本移除 `mariadb`/`mysql` 两个 shim；`mysqld` 占用时提示且不强制删除 | P0 |
| T-UNINSTALL-POSTGRES-01 | P-02 | 卸载 PostgreSQL 非活动/活动版本 | 删除在后台执行，界面不冻结；目录、记录清理；最后一个版本移除 `psql`/`pg_dump` 两个 shim；`postgres` 占用时提示 | P0 |
| T-UNINSTALL-NODEJS-01 | P-02 | 卸载 Node.js 非活动/活动版本 | 删除在后台执行；目录、记录清理；最后一个版本移除 `node`/`npm`/`npx` 三个 shim；`node.exe` 占用时提示 | P0 |

### 3.4 PATH 与 shim

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-PATH-01 | P-01 | 安装器保持勾选加入 PATH 并首次打开 GUI（或 `newenv init --path=add`） | 仅用户 PATH 增加 `<install_root>\bin`，且位于用户 PATH 前部；其他条目保留；新终端生效 | P0 |
| T-PATH-02 | P-02 | 移除 PATH | 只删除 NewEnv 添加的条目；用户 PATH 其他条目保留 | P0 |
| T-PATH-03 | P-04 | 检测 Store Python 别名 | 提示顺序风险；可调整 | P1 |
| T-PATH-04 | P-05 | PATH 中已有真实运行时 | 显示实际解析顺序；不静默覆盖 | P1 |
| T-PATH-05 | P-01 | 安装器取消勾选加入 PATH 并首次打开 GUI（或 `newenv init --path=skip`） | 安装成功；可用 `<install_root>\bin\newenv.exe` 完整路径；PATH 未改变 | P0 |
| T-PATH-06 | P-05 | 系统 PATH 中已有 Python/PHP/Go | `doctor` 提示系统级冲突；不承诺 shim 必然优先 | P1 |
| T-PATH-07 | P-02 | 加入 PATH 后用户再修改 PATH，再移除 NewEnv | 用户后来新增的条目保留；只删除 NewEnv 条目 | P1 |
| T-SHIM-01 | P-02 | `where.exe php` / `where.exe python` / `where.exe go`（PowerShell 的 `where` 是 Where-Object 别名） | 指向 `<install_root>\bin` | P0 |
| T-SHIM-02 | P-02 | 运行 shim，检查退出码 | 退出码透传；stdin/stdout 正常 | P0 |
| T-SHIM-03 | P-02 | active 指向损坏版本 | 明确错误；不崩溃、不静默回退其他版本 | P1 |
| T-SHIM-04 | P-10 | 已安装但无 active 时运行 shim | 返回 `NotActive`；提示 `newenv use` 或选择版本；退出码非 0 | P0 |
| T-SHIM-05 | P-02 | 检查 pip/venv/Composer 等入口 | NewEnv 不创建对应 shim；不承诺这些工具可用 | P1 |
| T-SHIM-06 | P-02 | `python3.exe` shim | active 为 Python 3 时指向其 `python.exe` 且退出码正确；active 为 Python 2.7.18 时提示当前版本不提供该命令，不转发到 Python 2 | P1 |
| T-SHIM-JAVA-01 | P-03 | JDK 8 为 active 时运行 `jshell` / `jlink` / `jmod` | 提示当前版本不提供该命令；不出现“executable not found” | P1 |
| T-SHIM-JAVA-02 | P-03 | JDK 11+ 为 active 时运行同一组命令 | 正常转发到对应 JDK 的 `bin` | P1 |

### 3.5 来源与网络

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-NET-01 | P-01 | 断网后安装 | 明确离线错误；不产生安装记录 | P0 |
| T-NET-02 | P-01 | 下载中断后重试 | 同源续传或安全重下；最终校验通过 | P0 |
| T-NET-03 | P-01 | 官方源超时，镜像可用 | 自动回退；界面显示实际来源 | P0 |
| T-NET-04 | P-01 | 所有来源失败 | 汇总每个来源原因；可重试 | P0 |
| T-NET-05 | P-01 | 镜像返回 404/500 | 继续下一来源；不安装坏文件 | P1 |
| T-NET-06 | P-01 | 慢速来源 | 不无限等待；超时后回退 | P1 |
| T-NET-07 | P-01 | 两个源可用且速度差异明显 | 探测后选择更快的源；界面显示各源测速 | P1 |
| T-NET-08 | P-01 | 下载中断后重新执行安装 | 从 `.part` 已有字节续传，不从头下载 | P1 |

### 3.6 校验与安全

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-SEC-01 | P-01 | 篡改下载文件（fixture） | SHA-256 失败；删除坏文件；尝试下一源 | P0 |
| T-SEC-02 | P-01 | 大小不符 | 拒绝安装 | P0 |
| T-SEC-03 | P-01 | 构造 zip-slip 压缩包 | 拒绝越界路径；不写安装根目录外 | P0 |
| T-SEC-04 | P-01 | manifest 含 HTTP URL | 校验失败；不下载 | P1 |
| T-SEC-05 | P-01 | manifest 含未知 postInstall | 拒绝加载；不执行 | P1 |
| T-SEC-06 | P-01 | 下载包内含脚本 | 不执行包内脚本 | P1 |

### 3.7 状态与恢复

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-STATE-01 | P-02 | 在虚拟机副本中依次截断四类有备份的 JSON，再分别尝试双份损坏和主文件为未来版本 | 有效备份可恢复。双份损坏或未来版本报错并保留文件 | P0 |
| T-STATE-08 | P-02 | 旧目录升级后修改数据库端口和用户，再损坏用户密码 JSON 后尝试修改用户 | 原配置可读取，无密码备份。损坏时拒绝修改 | P0 |
| T-STATE-02 | P-02 | 安装中强制结束进程 | 重启后识别临时目录；可清理/恢复 | P0 |
| T-STATE-03 | P-02 | GUI 与 CLI 并发安装不同版本 | 成功操作的记录都保留，锁超时有提示 | P1 |
| T-STATE-04 | P-02 | 记录存在但目录被删 | 标记 broken；提供重新安装/卸载 | P1 |
| T-STATE-05 | P-02 | 目录存在但记录缺失 | 提示发现未登记版本；可修复或删除 | P2 |
| T-STATE-06 | P-02 | 检查 `state.json` 契约 | 包含 `schemaVersion: 2`、`active`、`installed`、`commands`，接管用户环境变量时包含 `envOwnership`；不再写旧 `javaHome` 字段 | P1 |
| T-STATE-07 | P-01 | 用旧版 `schemaVersion: 1` 且带 `javaHome` 备份的 `state.json` 启动，执行启用/停用/卸载 | 自动把 `javaHome` 迁移到 `envOwnership.JAVA_HOME`；原值备份、托管值、启用状态不丢失；下一状态写入后 `schemaVersion` 变为 2 且无 `javaHome` | P0 |

### 3.8 磁盘与路径

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-DISK-01 | P-01 | 模拟磁盘不足 | 安装前或下载中明确提示；无半安装 | P0 |
| T-DISK-02 | P-01 | 长路径（深层项目目录） | 运行时不因 NewEnv 路径过长失败；有提示 | P1 |
| T-DISK-03 | P-01 | 自定义安装根目录只读 | 明确权限错误；不产生半安装；提示检查权限或重新选择目录 | P1 |
| T-DISK-04 | P-07 | 自定义根目录路径过长 | 选择时提示风险；安装后运行时仍可启动，或明确拒绝 | P1 |

### 3.9 UI

| ID | 前置 | 步骤 | 预期 | 优先级 |
|---|---|---|---|---|
| T-UI-01 | P-02 | 中文输入法输入/切换 | 不崩溃；输入正常 | P1 |
| T-UI-02 | E-04 | 125%/150% DPI | 布局不重叠、不截断 | P1 |
| T-UI-03 | P-01 | 空列表/加载中/错误态 | 状态清晰，有下一步 | P1 |
| T-UI-04 | P-02 | 下载/启用/切换/删除主流程 | 不依赖 CLI 可完成 | P0 |
| T-UI-05 | P-02 | Nginx 或 Tomcat 运行/启动中点击窗口关闭按钮或 Alt+F4；分别选择取消与确定；服务未运行时关闭窗口 | 有服务运行时弹出确认框并列出正在运行的服务（如 Nginx、Tomcat），提供「取消」（留在应用，服务继续运行）与「确定并退出」（先停止运行中的服务再退出，无残留进程/端口）；无服务运行时直接关闭；暂不做托盘化或退出后服务继续运行 | P1 |
| T-UI-06 | P-02 | 打开概览，查看指标卡与摘要卡并依次点击运行时/站点/数据库/下载管理摘要 | 显示「应用内存」「CPU 状态」「内存状态」，指标卡无顶部色条，带图标与状态徽标（仅高负载时转危险色）；CPU 与内存占用条底部对齐在同一高度；后两项为整机状态且不会误读为应用占用；数值每 2 秒刷新；摘要卡依次为运行时、站点、数据库、下载管理，分别用蓝/绿/琥珀/中性色区分，带图标并可点击分别跳转到环境/网站/数据库/下载管理页；不崩溃 | P1 |
| T-UI-07 | P-02 | 打开日志页，制造一次成功操作和一次失败操作；在搜索框输入关键字；切换最新在前/时间正序 | 应用日志与错误日志上下分栏显示，行内时间戳等宽、按级别着色并带级别徽标；错误行高亮；搜索按关键字过滤两个分栏并显示匹配/总行数，无匹配有提示；可切换排序；长行自动换行；刷新、复制、分别清空有效 | P1 |
| T-UI-08 | P-02 | 设置页加入/移除 PATH；启用/禁用下载缓存；点击清理缓存查看确认弹窗后取消/确认；点击各路径「复制」 | 除日志页外不显示页面级「刷新」按钮（环境/数据库/网站/设置通过侧栏进入时自动刷新数据）；PATH 与缓存状态显示彩色状态徽标；路径为等宽字体并可换行/复制（有复制成功提示）；清理缓存先弹出统一确认弹窗（Esc 取消、Enter 确认）；缓存状态持久化；确认后缓存大小归零；失败有明确提示 | P1 |
| T-UI-09 | P-02 | 依次点击侧栏「环境 / 网站 / 数据库」，再切换页内二级列表 | 主侧栏为概览 / 环境 / 网站 / 数据库 / 下载管理 / 日志 / 设置 / 关于；「环境」二级列表包含全部运行时并分组（编程语言 / 数据库 / 网站），数据库页仅含 MySQL / MariaDB / PostgreSQL（SQLite 是命令行工具，仅出现在「环境」页的数据库分组），网站页仅含 Nginx / Tomcat / Caddy；进入分类默认显示第一个运行时（环境 → Python、数据库 → MySQL、网站 → Nginx）；切换二级列表时右侧版本内容更新，提示与待确认删除被清空 | P1 |
| T-UI-10 | P-02 | 切换深色/浅色主题，在网站 → Nginx 与网站 → Tomcat 打开版本下拉菜单并悬停/选择条目 | 深色主题下拉菜单背景、边框/环与页面背景有清晰区分度，菜单悬停/选中项与菜单背景可辨；浅色主题保持原有观感 | P2 |
| T-UI-11 | P-02 | 打开站点新建/编辑弹窗、删除确认弹窗、错误弹窗、退出确认弹窗与清理缓存确认弹窗；分别按 Esc 与 Enter；拖动新建/编辑弹窗标题栏；在错误弹窗注入超长错误内容 | 所有弹窗使用半透明遮罩与高出背景的对话框表面，不显示 Esc/Enter 操作说明；弹窗覆盖整个主窗口而非嵌在网站页内，新建表单高度固定且内容区内部滚动；Esc 关闭/取消当前弹窗，Enter 确认（新建/编辑表单为保存）；弹窗打开后键盘焦点不误触底层按钮；新建/编辑弹窗整个顶部标题栏区域（含标题上方内边距）均可拖动，拖动偏移不按窗口尺寸硬限制（单窗口边界自然裁切，主窗口较小时仍可自由移动），重新打开弹窗时位置复位，不出现与主界面错位重叠；超长错误内容在弹窗内部滚动而不撑出屏幕 | P1 |
| T-UI-12 | P-02 | 在「环境 → 任意运行时」启用一个版本，观察版本行；再停用该版本 | 仅当前启用版本行最左侧显示绿色竖条，其他行与停用后的该行不显示竖条；其余按钮/进度布局不偏移 | P2 |
| T-INSTALL-TOMCAT-01 | P-02 | 在「网站 → Tomcat」安装 11.0.30 / 10.1.63 / 9.0.125 并启用/停用/卸载 | 三个版本下载校验解压成功（布局校验 `bin\catalina.bat`、`lib\catalina.jar`、`conf\server.xml`）；不创建任何 shim、不产生 `NewEnv\bin` 变化；启用后 state.active 记录 tomcat 且提示默认版本；删除最后一个版本无残留；`NewEnv\bin` 与其它运行时不受影响 | P1 |
| T-INSTALL-TOMCAT-02 | P-02 | 安装历史版本 6.0.53、7.0.99、8.0.53、8.5.100、9.0.30、10.0.0、10.0.27（华为云）以及 5.5.36、7.0.79（仅 archive） | 版本列表共 15 项并按版本号倒序；华为云历史源可下载且 SHA-256 校验通过；5.5.36 使用通用 zip 且通过旧布局校验（`server\lib\catalina.jar`）；7.0.79 通过官方 archive 下载；历史版本安装时 CLI 给出 legacy 提示；均不创建 shim | P1 |
| T-TOMCAT-01 | P-02 | 网站 → Tomcat 顶部下拉选择 Tomcat/Java 版本；启动/重启/停止全局 Tomcat；校验 Java 兼容与端口占用；打开 webapps/conf/logs；运行中尝试切换/停用/删除版本 | 全局单 Tomcat 版本，顶部下拉只列已安装 Tomcat/Java 版本（Java 下拉与「环境 → Java」共用全局状态），网站 → Tomcat 不显示版本列表；跟随全局启用 Java 并在启动前检查兼容性；Tomcat 运行/启动中禁用版本下拉；只读解析 `conf/server.xml` HTTP/shutdown/connector 端口并检测占用，不修改 `server.xml`；异步启动并等待 HTTP 端口就绪；停止优先 `shutdown.bat` 超时终止进程树；Job Object 清理；控制台日志写 `<tomcat_root>\logs\newenv-console.log`；顶部状态条提供启动/重启/停止与打开目录（无 PID），环境 → Tomcat 保持版本列表页；运行中禁止切换/停用/卸载当前版本 | P0 |
| T-INSTALL-SQLITE-01 | P-02 | 在「环境 → 数据库分组 → SQLite」安装 3.55.0 / 3.54.1 / 3.53.4 / 3.52.0 / 3.51.3 / 3.50.4 / 3.44.2，启用、切换、停用、卸载 | 版本列表 7 项；数据库页二级列表不含 SQLite；所有版本从 `www.sqlite.org` 下载并通过 SHA-256 校验、根目录解压出 `sqlite3.exe`、`sqlite3 --version` smoke check 通过；启用后 `sqlite3 --version` 指向对应版本；卸载最后一个版本移除 `sqlite3.exe` shim；不产生其他文件/注册表副作用 | P1 |
| T-INSTALL-CADDY-01 | P-02 | 在「网站 → Caddy」安装 2.11.9 / 2.11.8 / 2.11.7 / 2.11.4，启用、切换、停用、卸载；分别测试代理与官方源（断网/禁用代理模拟回退） | 版本列表 4 项；`gh-proxy.com` 与 GitHub 官方源下载的文件均与 manifest SHA-256（GitHub Release asset digest）一致，篡改/截断会被校验拒绝；根目录解压出 `caddy.exe`、`caddy version` smoke check 通过；启用后 `caddy version` 指向对应版本；来源显示「GitHub 代理」或「官方源」；卸载最后一个版本移除 `caddy.exe` shim | P1 |
| T-SITE-01 | P-02 | 网站 → Nginx 顶部启动/重启/停止全局 Nginx；新建静态站点（弹窗不提供启用选项，保存后默认不启用），选择根目录/入口 index.html，保存并校验（表单不出现 Nginx 版本选择），再在站点列表点击启用；再依次点击站点「启用 / 禁用」、删除；用旧版 `sites/*.conf` include 配置升级后再启用/禁用 | 顶部状态条显示当前全局 Nginx 版本与运行中/已停止/异常（不显示 PID），提供启动/重启/停止；弹窗可拖动标题栏、可关闭，使用半透明遮罩与统一对话框表面，支持 Esc 关闭与 Enter 确认；弹窗按钮为「保存」，保存时直接写入并校验通过，不再展示 diff 或二次确认；保存成功提示不包含「校验通过」字样，仅失败时反馈错误；`sites.json` 为 schemaVersion 3，不包含站点级 Nginx 版本；新建即生成 `config/nginx/sites/<id>.conf` 与 `logs/nginx/<id>/`；首次启动时生成 `config/nginx/enabled.conf` 并在全局启用 Nginx 版本 `conf/nginx.conf` 插入指向 `enabled.conf` 的受控 include 标记块并备份；`nginx -t` 通过；站点禁用只更新 `enabled.conf` 与 `sites.json`，站点 `.conf` 内容保持不变；任何一步失败都自动回滚，Nginx 启停/重启与站点操作失败弹窗展示错误详情（超长内容内部滚动），新建/编辑失败在表单内展示；删除才移除 `.conf`、删除日志目录并更新 `sites.json`；旧版 `sites/*.conf` include 标记块自动迁移为 `enabled.conf`；网站 → Nginx 不展示版本列表，环境 → Nginx 保持原版本页 | P0 |
| T-SITE-02 | P-02 | 新建 PHP 站点（勾选 PHP，注意 FastCGI 端口自动分配不可改）；校验端口冲突、无域名独占端口、同端口域名重复；删除/禁用 PHP 站点或引用版本尝试卸载 PHP；卸载当前全局 Nginx 版本 | 端口从 9000–9100 找第一个未被系统及其它站点占用的并持久化；列表不显示 FastCGI 端口，仅在新建/编辑页显示；站点行采用两行布局：首行名称前显示绿色（启用）/灰色（禁用）小方块，站点名称过长时单行省略并用 tooltip 展示完整名称，右侧编辑/启用禁用/删除按钮固定宽度不收缩；次行按固定地址列（最长相当于 `aaa.bbb.ccc.ddd:eeeee` 的 `ip:port` 长度，优先显示域名，无域名显示 `ip:port`，超出截断并 tooltip 完整内容）→ 固定宽度 PHP 版本（`PHP8.x`，PHP 与版本号之间无空格）/静态站点徽标 → 可点击根目录（过长省略并 tooltip 完整路径）排列，PHP/静态站点文案长度变化不会挤压路径且所有站点路径左对齐，名称或自定义域名过长不会挤压 PHP 与路径；点击列表中根目录用资源管理器打开该目录（悬停有手型光标、主题色背景与下划线，tooltip 提示打开方式并展示完整路径；目录不存在时消息条报错，不静默失败）；`index.php` 仅 PHP 启用时可勾选；冲突均阻止保存并提示；禁用 PHP 时 version/fastcgiPort 置 null、`.php` 返回 404；引用站点的 PHP 版本禁止卸载并列出站点名称；当前全局 Nginx 版本仍有站点时禁止停用/卸载，切换全局 Nginx 后旧版本可卸载 | P0 |
| T-SITE-03 | P-02 | 在站点域名旁点击「修改 hosts」按钮；取消/同意 UAC；手动在 Notepad 添加域名后访问站点 | 点击弹 UAC；同意后以管理员 Notepad 打开 `C:\Windows\System32\drivers\etc\hosts`，NewEnv 不自动写入/猜测 hosts；用户手动保存并启动/重载 Nginx（阶段 A 不自动启动）后可访问配置的站点 | P1 |
| T-SITE-04 | P-02 | 网站 → Nginx 顶部下拉切换已安装 Nginx 版本；顶部启动/重启/停止全局 Nginx；站点仅用启用/禁用控制是否参与配置；停用最后站点后确认自动停止；强制结束 NewEnv | 所有站点统一使用全局启用的单个 Nginx 版本，站点配置不保存 Nginx 版本；网站 → Nginx 顶部下拉只列已安装 Nginx 版本，选中值与环境 → Nginx 一致，切换运行中版本时校验现有站点配置并事务切换、失败回滚，原站点保持可访问；顶部状态条显示全局版本与运行中/已停止/异常（无 PID）并提供启动/重启/停止；站点行只有编辑、启用/禁用、删除；启动顺序先 php-cgi 后 Nginx，停止先 Nginx 后 php-cgi，最后一个启用站点禁用后自动停止 Nginx；每站点独立 php-cgi 监听持久化端口并写 `logs/phpcgi/<port>/php-cgi.log`；端口被占时不启动 Nginx、不改持久化端口；失败时配置与运行状态回滚；Job Object 在 NewEnv 退出/崩溃后清理进程树；停止前校验 PID/可执行路径；环境 → Nginx 保持原版本页 | P0 |
| T-SITE-05 | P-02 | 新建/编辑 Nginx PHP 站点，切换「基础信息 / PHP配置」标签；PHP 未启用时查看并尝试修改 PHP 配置；启用 PHP 后修改常用参数、勾选扩展并保存；再测试异常配置与配置变更 | 标签页始终可见、切换不丢未保存输入；PHP 未启用时字段禁用并提示且保存后配置值保留；启用后常用参数初值来自当前 PHP 版本 `php.ini`，扩展列表来自 `ext\php_*.dll`（`opcache` 可勾选）；非法大小、`post_max_size < upload_max_filesize`、缺失扩展等阻止保存并自动切到「PHP配置」标签；保存后生成 `config/php/<site-id>/php.ini`（绝对 `extension_dir`、站点覆盖值、所选扩展），旧站点首次保存继承当前版本已有扩展/值；php-cgi 以站点配置目录作为 `PHPRC` 启动；仅 PHP 配置变化时只重启该站点 php-cgi，不重载 Nginx；预检/启动失败时回滚配置与旧进程；删除站点清理对应 PHP 配置目录；Caddy 站点复用相同结构/运行逻辑（本期 UI 入口为 Nginx） | P1 |

## 4. 验收步骤（摘要）

M1（CLI）验收：

1. 干净快照 P-01；
2. 在 P-01 和 P-07 快照分别通过安装器安装（默认/自定义安装目录，首次 GUI 自动初始化），各完成一次安装；
3. 运行 `newenv install` 安装 PHP、Python、Go、Java 各一个版本，确认状态为“已安装未激活”，命令返回 `NotActive`；
4. 运行 `newenv use` 显式激活，新开终端验证命令；
5. 安装第二个版本并切换；
6. 卸载非活动版本；再验证活动版本“选择替代版本”和“卸载并停用”两种路径；
7. 检查目录、`bootstrap.json`、`state.json`、PATH、shim；
8. 执行异常用例 T-INSTALL-ROOT-03、T-INSTALL-ROOT-06、T-SEC-01、T-NET-01、T-NET-03、T-STATE-02。

M2/M3（UI）验收：

1. 干净快照 P-01，完成安装器安装（选择安装目录和是否加入 PATH）、首次 GUI 自动初始化；
2. 仅用 UI 完成安装（确认为“已安装未激活”）、激活、切换、卸载；
3. 激活后新终端验证；
4. 检查错误文案、日志入口、打开目录；
5. 在 E-02/E-03/E-04 复跑主流程；
6. 在“加入 PATH”和“暂不加入”两种选择下各跑一次主流程。

## 5. 故障注入 fixture

M1 需要准备：

- 本地 HTTP 服务：正常、慢速、404、500、断流；
- 错误 SHA-256 的 manifest 条目；
- 截断/损坏的 zip；
- 含 `..\`、绝对路径、盘符的 zip；
- 大小不符的 artifact；
- 无网络环境；
- 只读安装目录；
- 被占用文件的版本目录。

fixture 只用于测试，不进入发布包。

## 6. 自动化与手动

| 范围 | 方式 |
|---|---|
| manifest 解析、版本排序、来源回退决策 | 单元测试 |
| 安装根目录校验、bootstrap 读写 | 单元测试 + 集成测试 |
| 下载/校验/解压/安装流水线 | 集成测试 + 本地 HTTP fixture |
| 状态原子写、崩溃恢复 | 集成测试 |
| shim 解析/退出码/环境变量 | 集成测试 |
| PATH 修改/移除 | 集成测试 + 受控注册表 fixture（谨慎） |
| UI 主流程、中文输入、DPI | 手动/UI 测试 |
| 干净 VM 全流程 | 手动，发布前必做 |

## 7. 发布门槛

- [ ] 所有 P0 用例通过；
- [ ] P1 用例通过或有明确豁免记录；
- [ ] E-01 覆盖[清单](../../assets/manifests/manifest.json)中全部运行时的安装、激活、切换和卸载，按 3.1 逐项记录版本。
- [ ] 安装后为“已安装未激活”，显式激活后命令才生效；
- [ ] 默认安装根目录和自定义安装根目录各完成一次安装；
- [ ] 选择加入 PATH 和跳过 PATH 两种路径都验证；
- [ ] 移除 PATH 时保留用户后续新增条目；
- [ ] NewEnv 不创建 pip/venv/Composer 等包管理器 shim；
- [ ] 异常用例不破坏已有安装；
- [ ] 无 UAC、不修改系统级 PATH、无软链接；
- [ ] 日志能定位失败阶段和来源；
- [ ] 测试结果归档到发布记录。

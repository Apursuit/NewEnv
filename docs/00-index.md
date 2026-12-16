# DevHub 文档索引

> 状态：草案（待评审）｜最后更新：2026-12-16｜适用阶段：首期（Phase 1）

## 1. 这套文档解决什么问题

DevHub 的首期目标不复杂，但涉及产品边界、Windows 平台细节、下载来源、安装状态和安全校验。文档的作用是：

1. 把“首期做什么、不做什么”固定下来，防止范围膨胀；
2. 在写代码前暴露关键决策与风险；
3. 为 M0-M3 提供可执行的验收标准；
4. 让后续维护者知道每个设计为什么这样做。

## 2. 阅读路径

**产品/范围评审**

1. [PROJECT.md](../PROJECT.md)
2. [01-product/vision.md](01-product/vision.md)
3. [01-product/scope.md](01-product/scope.md)
4. [05-roadmap.md](05-roadmap.md)

**架构评审**

1. [02-architecture/overview.md](02-architecture/overview.md)
2. [02-architecture/project-structure.md](02-architecture/project-structure.md)
3. [02-architecture/manifest.md](02-architecture/manifest.md)
4. [02-architecture/runtime-adapters.md](02-architecture/runtime-adapters.md)
5. [adr/](adr/) 下的决策记录

**实现参考**

1. [reference/README.md](reference/README.md)
2. `.ref/` 下的 GPUI / GPUI Kit 本地文档（不提交）

**测试/发布评审**

1. [04-quality/test-matrix.md](04-quality/test-matrix.md)
2. [04-quality/phase-a-vm-checklist.md](04-quality/phase-a-vm-checklist.md)
3. [04-quality/phase-b-vm-checklist.md](04-quality/phase-b-vm-checklist.md)
4. [04-quality/tomcat-vm-checklist.md](04-quality/tomcat-vm-checklist.md)
5. [04-quality/risks.md](04-quality/risks.md)
6. [03-ux/flows.md](03-ux/flows.md)

## 3. 文档地图

| 文档 | 内容 | 状态 |
|---|---|---|
| [../README.md](../README.md) | 愿景、首期摘要、文档入口 | 草案 |
| [../PROJECT.md](../PROJECT.md) | 当前里程碑唯一事实来源 | 草案 |
| [01-product/vision.md](01-product/vision.md) | 长期愿景与非首期能力地图 | 草案 |
| [01-product/scope.md](01-product/scope.md) | 用户故事、范围边界、验收标准 | 草案 |
| [02-architecture/overview.md](02-architecture/overview.md) | 分层、数据模型、安装流水线、目录布局 | 草案 |
| [02-architecture/project-structure.md](02-architecture/project-structure.md) | workspace、四个 crate、模块边界与迁移步骤 | 草案 |
| [02-architecture/manifest.md](02-architecture/manifest.md) | manifest schema、来源回退、版本收录策略 | 草案 |
| [02-architecture/runtime-adapters.md](02-architecture/runtime-adapters.md) | PHP/Python/Go/Java 的安装差异与适配器契约 | 草案 |
| [03-ux/flows.md](03-ux/flows.md) | 首启、安装、切换、卸载、错误恢复 | 草案 |
| [04-quality/test-matrix.md](04-quality/test-matrix.md) | 环境矩阵、功能/异常/回归用例 | 草案 |
| [04-quality/phase-a-vm-checklist.md](04-quality/phase-a-vm-checklist.md) | Nginx 站点配置阶段 A 的 VM 验证清单 | 已完成 |
| [04-quality/phase-b-vm-checklist.md](04-quality/phase-b-vm-checklist.md) | Nginx 站点运行层阶段 B 首版的 VM 验证清单 | 已验证通过 |
| [04-quality/tomcat-vm-checklist.md](04-quality/tomcat-vm-checklist.md) | Tomcat 运行层阶段 A 首版的 VM 验证清单 | 已验证通过 |
| [04-quality/risks.md](04-quality/risks.md) | 风险登记与缓解措施 | 草案 |
| [05-roadmap.md](05-roadmap.md) | M0-M3 目标、任务、退出标准 | 草案 |
| [reference/README.md](reference/README.md) | 本地参考文档的版本、来源与拉取方式 | 草案 |
| [notes/m0-findings.md](notes/m0-findings.md) | M0 验证记录模板 | 待填写 |

## 4. 架构决策记录（ADR）

| 编号 | 决策 | 状态 |
|---|---|---|
| [ADR-0001](adr/0001-core-ui-separation.md) | 核心逻辑与 UI 分离，CLI 先行 | 已接受（项目所有者决定） |
| [ADR-0002](adr/0002-manifest-first.md) | manifest 驱动，不在 UI 中实时抓取官网 | 已接受（项目所有者决定） |
| [ADR-0003](adr/0003-shim-and-single-path-dir.md) | 单一 shim 目录 + active 配置，不建软链接 | 已接受（项目所有者决定） |
| [ADR-0004](adr/0004-gnu-toolchain-constraint.md) | 首期使用 GNU 工具链，不使用 MSVC | 已接受（项目所有者决定） |
| [ADR-0005](adr/0005-per-user-install-root.md) | 安装根目录由用户选择，默认 `%LOCALAPPDATA%\DevHub` | 已接受（项目所有者决定） |

## 5. 决策状态

### 5.1 已确认

| 编号 | 决策 | 结论 | 影响 |
|---|---|---|---|
| D-01 | 安装根目录 | 首启或 `devhub init` 由用户选择，默认 `%LOCALAPPDATA%\DevHub`；固定指针 `bootstrap.json` 位于该默认目录 | 目录布局、PATH、卸载、测试 |
| D-02 | PATH 接管方式 | 由用户选择是否加入；加入时前置到用户 PATH，移除时只删除 DevHub 条目；可跳过、可撤销 | 首启/init 流程、shim 可用性 |
| D-07 | 状态模型 | `未安装 → 已安装未激活 → 已激活 → 损坏`；安装不自动激活 | CLI/UI 流程、shim、测试 |
| D-08 | 未激活 shim | 运行时已有安装版本时保留 shim；无 active 返回 `NotActive`；最后一个版本卸载后移除 shim | shim 生命周期、卸载 |
| D-09 | 活动版本卸载 | 选择替代版本，或“卸载并停用”；停用清空 active，不自动选择其他版本 | 卸载流程、状态一致性 |
| D-10 | PATH 语义 | 前置加入；移除只删除 DevHub 条目；广播环境变更；系统级冲突由 `doctor` 提示 | PATH 实现、测试 |
| D-11 | 重新加载 | “重新加载”只读取本地 manifest 和状态，不联网；版本列表随应用更新 | UI 文案、manifest 维护 |
| D-12 | app/core 边界 | app 不做业务 IO；允许系统目录选择器、打开目录/日志、剪贴板等平台 UI 能力 | 分层实现 |
| D-13 | state.json 契约 | 记录 schemaVersion（2）、active、installed、commands、envOwnership（按变量名的用户环境变量所有权记录）；根目录只在 bootstrap；旧版 `javaHome` 读取时迁移到 `envOwnership.JAVA_HOME` | 状态读写、shim、系统生效 |
| D-14 | VC++ 运行库 | 做只读检测：设置页检查注册键并核对 System32 哨兵 DLL 是否实际存在，两者均满足才判定已安装；缺失项给出微软官方下载链接，由用户自行安装，DevHub 不自动安装、不提权；运行时仍可能因缺 DLL 启动失败，按 smoke check 失败处理并给出诊断 | 设置页检测、smoke check 失败处理、错误提示 |
| D-15 | M1 初始化 | 增加 `devhub init` 与 `devhub config`；`devhub.exe` 位于 `<install_root>\bin` | M1 验收、CLI |
| D-16 | 包管理器边界 | 只提供运行时本体；不管理 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle | 范围、shim、测试 |
| D-17 | Java 范围与 JAVA_HOME | 首期 Temurin JDK 27.0.1.1+4 / 26.0.2.1+1（非 LTS）、11.0.33.1+1 / 17.0.21.1+2 / 21.0.13.1+2 / 25.0.5.1+2 LTS，以及 8u514-b01 / 8u512-b09 / 8u504-b01 / 8u502-b07 / 8u492-b09 / 8u482-b08，x64；激活时接管用户级 `JAVA_HOME`，先备份原值，停用/卸载时按条件恢复；不把 JDK `bin` 加入 PATH | Java 安装、激活、卸载、shim |
| D-18 | Nginx 范围 | 首期收录 Windows 官方 zip：mainline 1.31.11、stable 1.30.9、legacy 1.28.3–1.0.15，共 17 个版本，x64；官方源 + 华为云镜像；运行时只做下载、解压、删除与全局切换，不启动/停止/重载服务；站点配置（阶段 A）仅修改 `conf/nginx.conf` 的受控 include 标记块，启用清单为 `config/nginx/enabled.conf` | Nginx 安装、切换、卸载、shim、UI、站点配置 |
| D-19 | MariaDB 范围 | 首期收录 Windows 官方 zip（archive）：12.3.4 stable、11.8.10 / 11.4.14 / 10.11.20 / 10.6.28 LTS，x64；官方源 + 阿里云镜像；只做下载、解压、删除与全局切换，不初始化数据目录、不注册或启停服务，只 shim 客户端 `mariadb`/`mysql` | MariaDB 安装、切换、卸载、shim、UI |
| D-20 | PostgreSQL 范围 | 首期收录 EDB 官方 Windows binaries zip：17.10 / 17.9 / 17.8 / 16.11 / 15.15，x64；单源（无国内镜像）；只做下载、解压、删除与全局切换，不 initdb、不注册或启停服务，只 shim 客户端 `psql`/`pg_dump` | PostgreSQL 安装、切换、卸载、shim、UI |
| D-24 | LLVM MinGW 范围 | 首期收录 6 个版本（20261202 / 20261117 / 20261104 / 20261020 / 20261006 / 20260602），UCRT x64；SHA-256 取 GitHub asset digest；shim 九个命令（clang/clang++/gcc/g++/cc/c++/c99/c11/mingw32-make）；工具链自包含，无需 CPATH/LIBRARY_PATH/GCC_EXEC_PREFIX；不 shim 内部 clang-23.exe 与交叉前缀工具；不含 cmake；VM 实测通过 | LLVM MinGW 安装、切换、卸载、shim、UI |
| D-25 | GitHub 代理加速 | 大文件下载引入 `gh-proxy.com` 拼接代理（priority 10），官方源保留为 20，清华镜像仅对存在该版本的条目用 30；校验值仍取官方 digest，代理仅作传输通道；实测 182 MB 用时 85 秒且 SHA-256 与官方一致；同时记录小文件 7 代理逐字节比对一致，排除篡改误判 | LLVM MinGW 下载源、后续大包运行时 |
| D-23 | 状态单写者 | `state.json` 的所有写操作经唯一 writer 线程串行执行 load → modify → atomic save；唯一例外是 `config.rs` 的 `init` 分支——writer 尚未启动，需写入初始空状态，此后所有写操作均走 writer；消除并发安装完成时的状态覆盖 | 安装/启用/删除并发一致性 |
| D-22 | 下载管理 | 安装任务并发，不因单个下载阻塞其它操作；任务条显示中文阶段、结构化来源（前缀弱化/主体强调）、实时速度/峰值与完成/失败用时，右上角 `×` 删除、失败可重试；任务历史持久化到 `config/download-history.json`（含完成/失败/暂停、峰值、来源、完成时间与用时），运行中恢复为暂停可继续；删除/清空任务同步清理对应 `.part`，被占用时记录 `config/pending-partial-cleanup.txt` 并在启动加载前兜底清理；来源显示统一由 core 注册表格式化（`下载源：TUNA · 清华大学（host）` / `官网：Go（host）` / `本地缓存`） | 下载管理页、core 取消标志、任务历史与残留清理 |
| D-21 | Node.js 范围 | 首期收录官方 Windows zip：26.15.0 / 24.24.0 / 22.24.0 三个 LTS，以及 legacy LTS 最终版 20.20.2 / 18.20.8 / 16.20.2 / 14.21.3，x64；官方 + TUNA / 腾讯云 / 南京大学 / npmmirror（26 与 legacy 另有华为云，24/22 无文件）；shim `node`/`npm`/`npx`，`npm`/`npx` 由 `node.exe` 执行 JS 入口，不生成 `.cmd`，不 shim `corepack`；`npm i -g` 的全局包随版本删除 | Node.js 安装、切换、卸载、shim、UI |
| D-26 | Nginx 站点配置（阶段 A） | `config/sites.json` schema 2（站点不保存 Nginx 版本；v1 自动迁移）；所有站点生成 `config/nginx/sites/<id>.conf`，启用清单 `config/nginx/enabled.conf`；写前备份、`nginx -t` 校验与回滚；新建/编辑/启动/重启/停用直接执行，删除保留确认；不做伪静态模板、HTTPS、站点级 php.ini | 站点配置、UI、测试 |
| D-27 | Nginx 站点运行层（阶段 B 首版） | 统一使用全局启用的单个 Nginx 版本（网站 → Nginx 顶部下拉选择已安装 Nginx 版本，切换版本时校验现有站点配置并事务切换，失败回滚）；Windows Job Object（KILL_ON_JOB_CLOSE）+ 进程树、PID/可执行路径校验；每站点独立 `php-cgi.exe`，持久化端口，日志写 `logs/sites/<id>/php-cgi.log`；网站 → Nginx 顶部统一显示 Nginx 运行状态并提供启动/重启/停止，站点行只保留编辑/启用禁用/删除；启动先 php-cgi 后 Nginx，停止先 Nginx 后 php-cgi，最后站点禁用后自动停止 Nginx；失败回滚配置与运行状态；不显示 PID、不注册系统服务、不自动改防火墙、不提权 | 运行层、UI、测试 |
| D-28 | Tomcat 运行层（阶段 A 首版） | 全局单 Tomcat 版本，跟随全局启用 Java 并做启动前兼容性检查；网站 → Tomcat 顶部下拉选择已安装 Tomcat 与已安装 Java 版本（Java 修改全局启用 Java），不再显示版本文列表，运行/启动中禁用下拉；`catalina.bat run` + Job Object 异步启动；只读解析 `conf/server.xml` HTTP/shutdown/connector 端口并检测占用，不修改 `server.xml`、不做应用部署/端口编辑；停止优先 `shutdown.bat` 超时终止；控制台日志写版本目录 `logs/devhub-console.log`；顶部状态与启动/重启/停止 + 打开 webapps/conf/logs，环境 → Tomcat 保持版本列表页；运行中禁止切换/停用/卸载；2026-12-16 VM 验证通过 | 运行层、UI、测试 |

### 5.2 待确认

以下决策会影响实现，文档中已给出推荐方案，但需要项目所有者确认或在 M0 验证后锁定：

| 编号 | 决策 | 推荐 | 影响 | 最晚确认时间 |
|---|---|---|---|---|
| D-03 | Python 发行版 | Python 3 使用官方 embeddable（stable 3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9；legacy 3.10.11 / 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4）；Python 2.7.18 使用官方 NuGet 包 `python2`（legacy，`nuget-x64`，源为 NuGet 官方 + nuget.azure.cn，需 VC++ 2008 x64 运行库 MSVCR90.dll）；只验证 `python.exe` 与布局；pip/venv 用户负责 | Python 运行时可用性 | MVP 已采用 |
| D-04 | PHP 来源 | 官方源优先；国内镜像可用性由 M0 验证 | 首期是否保留 PHP | M0 结束前 |
| D-05 | GPUI + GNU 兼容性 | M0 实测；不通过则暂停 UI，核心/CLI 继续 | M2 是否可开始 | M0 结束前 |
| D-06 | 版本收录范围 | 每个运行时保留最近 3 个 minor 的最新 patch；PHP 5.5.38–8.3.37 的最终 patch 作为 legacy 单独维护，不占 3 minor | 版本列表长度、维护成本 | M1 开始前 |

## 6. 术语

| 术语 | 含义 |
|---|---|
| 运行时（runtime） | DevHub 管理的一类开发工具，如 PHP、Python、Go、Java |
| 运行时本体 | 可执行文件、运行时目录和启动所需的最小环境；不包含 pip/venv、Composer 等包管理器 |
| 变体（variant） | 同一版本下的不同构建，如 PHP 的 NTS/TS、Python 的发行方式、不同架构 |
| manifest | DevHub 内部维护的版本清单；用户不需要提供或编辑 |
| adapter | DevHub 内部安装适配代码，负责运行时差异；不向用户暴露，也不需要用户提供 |
| artifact | 某个变体对应的一个可下载压缩包 |
| 安装记录 | 记录已安装运行时的版本、路径、来源、校验值、命令映射等信息 |
| 激活（active） | 某个运行时当前默认使用的版本 |
| 已安装未激活 | 版本已落盘并有安装记录，但尚未写入 active；运行命令返回 `NotActive` |
| shim | 放在统一 `bin` 目录中的转发程序，按名称解析并启动真实可执行文件；无 active 时给出明确错误 |
| 安装根目录 | 用户选择的 DevHub 数据根目录；默认 `%LOCALAPPDATA%\DevHub`，指针由固定 `bootstrap.json` 记录 |

## 7. 文档维护规则

1. **范围以 PROJECT.md 为准**：README 和架构文档可以描述愿景，但不能扩大首期承诺。
2. **难逆转的决策写 ADR**：目录布局、来源策略、shim 机制、工具链约束等。
3. **每篇文档有状态**：草案 / 评审中 / 已批准 / 已废弃。
4. **验收标准必须可执行**：写清楚前置条件、操作、预期结果。
5. **不写代码复述**：文档解释“为什么”和“边界”，实现细节以代码为准。
6. **评审后再进入下一里程碑**：M0 开始前完成产品/架构评审；M0 结束前锁定 D-04/D-05，M1 开始前锁定 D-03/D-06（D-01/D-02/D-07～D-16 已确认）。

## 8. 评审检查清单

- [ ] 首期范围与非目标是否清晰、无歧义？
- [ ] 每个用户故事是否有可验证的验收标准？
- [ ] 安装与激活是否明确分离，未激活状态是否有可行动提示？
- [ ] 安装根目录是否由用户选择，默认值与校验规则是否清楚？
- [ ] 目录布局、状态文件、卸载策略是否闭环？
- [ ] shim 的创建、未激活错误和最后一个版本卸载后的移除规则是否清楚？
- [ ] 下载来源、校验、失败恢复是否覆盖主要异常？
- [ ] PATH 是否由用户选择，加入/移除是否可逆、是否需要管理员权限？
- [ ] 项目结构（workspace 与四个 crate）是否可接受？
- [ ] GNU 工具链约束是否被所有文档一致遵守？
- [ ] 风险是否有关联的验证项和退出标准？
- [ ] 文档之间是否有链接失效或相互矛盾？

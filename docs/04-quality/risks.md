# 风险登记

按编号追踪。优先检查会损坏用户数据、影响现有环境或阻断启动的问题。发布前记录触发条件、处理结果及未关闭风险的接受理由。[测试矩阵](test-matrix.md)列出验证方式，[M0 记录](../notes/m0-findings.md)保留早期技术验证结论。

## 风险清单

| ID | 风险 | 概率 | 影响 | 触发信号 | 缓解措施 | 验证点 | 状态 |
|---|---|---|---|---|---|---|---|
| R-01 | GPUI/GPUI Kit 在 GNU 工具链下无法构建或运行 | 高 | 高 | M0 hello world 编译失败、窗口异常、输入法不可用 | M0 spike 已验证 GNU 下 debug/release 构建、窗口启动、点击、中文输入、字体和 DPI；失败则暂停 M2，由项目所有者决定后续方案（不擅自切换 MSVC） | M0：窗口、中文输入、打包 | 已验证通过 |
| R-02 | PHP Windows 包来源不可用或国内镜像缺失 | 高 | 高 | 官方站超时/TLS 失败；镜像无 Win zip | 官方源实测可用且支持 Range；接受“仅官方源 + 断点续传 + 明确失败”；无 Windows zip 镜像 | T-INSTALL-PHP-01 | 已核实（无镜像，官方可用） |
| R-03 | 范围膨胀（服务、hosts、数据库、项目级切换） | 高 | 高 | 新需求进入首期；PR/文档出现未列入范围的功能 | PROJECT.md 作为范围门禁；新需求进 Backlog，不进首期 | 每次里程碑评审 | 缓解中 |
| R-04 | Python 发行方式或目录布局不匹配，导致 `python.exe` 不可运行 | 中 | 高 | `python.exe` 无法运行、`stripPrefix` 不匹配或 `pip`/`venv` 检查失败 | Python 3 仅保留 python-build-standalone `install_only_stripped`（`tar.gz`，`stripPrefix: python/`，WSL 已核对大小与 SHA-256，npmmirror/NJU/LZU 镜像已核对），smoke check 执行 `python -m pip --version` 与 `python -m venv --help`；Python 2.7.18 NuGet 验证 `python.exe` 与 `python -m pip --version`，不检查 venv；第三方 `Scripts` `.exe` 命令由 `config/python-script-shims.json` 跟踪并对齐 `bin`，跳过静态保留名和用户已有文件 | T-INSTALL-PY-01/02/03/04/05、T-SHIM-07 | standalone 归档与镜像校验通过；动态 shim 单元测试通过；VM 实测待验证 |
| R-05 | GPUI Kit API 快速变化导致返工 | 中 | 中 | 升级 0.13.x 后编译失败/行为变化 | 锁定 `=0.13.0` 并提交 `Cargo.lock`；里程碑内不升级；UI 层薄 | M2 开始前 | 缓解中 |
| R-06 | PATH 冲突（Store Python 别名、已有运行时、系统 PATH） | 中 | 高 | `where.exe python` 指向 WindowsApps 或系统级运行时；shim 未生效 | 加入时前置到用户 PATH；移除只删除 NewEnv 条目；`doctor` 显示实际解析顺序；系统级冲突明确提示，不承诺 shim 优先 | T-PATH-03/04/06/07 | 待验证 |
| R-07 | 安全软件误报/SmartScreen 拦截 | 中 | 中 | 下载/运行 shim 被拦截；安装包被标记 | 保持 shim 简单；后续代码签名；提供校验值与来源；收集误报反馈 | M3 干净 VM | 待验证 |
| R-08 | 卸载/更新时文件被占用 | 中 | 中 | rename 失败；删除被拒绝 | 先检测占用；移入 trash 延迟删除；不强制 | T-UNINSTALL-03 | 待验证 |
| R-09 | manifest 被篡改或来源不可信 | 低 | 高 | 校验值与实际不符；远程清单被替换 | 首期内置清单；HTTPS；SHA-256；后续签名 | M1/M3 安全用例 | 缓解中 |
| R-10 | VC++ 运行库缺失或版本过旧导致运行时无法启动 | 中 | 中 | `php.exe` 启动报缺 DLL 或 `VCRUNTIME140.dll ... is not compatible`（如 PHP 8.6 需要 14.51+）；smoke check 失败 | 设置页只读检测三项运行库（System32 DLL 为主、注册表为辅）；2015–2026 校验 `vcruntime140.dll` 文件版本 ≥14.51，过旧时显示“版本过旧”并给出微软最新 v14 Redistributable 下载链接；按 smoke check 失败处理并展示运行时错误和日志；用户自行安装 | M1 安装 smoke check、设置页运行库区块、T-UI-LIBS-01 | 已缓解 |
| R-11 | 长路径/深层目录导致解压或运行失败 | 中 | 低 | 解压报路径过长；运行时找不到文件 | 安装器路径长度提示；使用短安装目录；必要时 `\\?\` 前缀；提示 | T-DISK-02/04 | 待验证 |
| R-12 | 镜像速度慢或超时，影响体验 | 高 | 中 | 首字节慢；下载停滞 | 并行测速选源；连接/请求超时；多源回退；跨源续传；显示来源 | T-NET-03/06/07/08 | 已缓解，待 VM 实测 |
| R-13 | 运行时许可/再分发限制 | 低 | 中 | 自建镜像或打包运行时 | 首期只链接官方/镜像 URL，不自建再分发；必要时法务确认 | M1 来源评审 | 缓解中 |
| R-14 | 文档与实现漂移 | 中 | 中 | 代码行为与文档不一致 | 每里程碑更新文档；PROJECT.md 范围门禁；评审记录 | 每次发布 | 缓解中 |
| R-15 | 状态文件损坏或并发写导致安装丢失 | 低 | 高 | 启动报 state 损坏；记录与目录不一致 | 单文件原子替换、跨进程锁、上一版有效配置备份，待虚拟机验证 | T-STATE-01/03、T-CONCURRENT-STATE-01 | 已缓解 |
| R-16 | GNU 下打包/签名工具链不完整 | 中 | 中 | M0/M3 打包失败 | M0 提前验证 release 构建；必要时使用跨平台打包脚本；不引入 MSVC | M0/M3 | 待验证 |
| R-17 | 用户选择网络盘/可移动盘/光盘/未就绪盘符/受保护目录/非空目录，导致安装失败或数据不可用 | 中 | 中 | 路径校验失败；安装后盘符消失；覆盖用户文件 | 安装器严格校验目录；拒绝 UNC/网络盘/可移动盘/光盘/未就绪盘符/盘符根/受保护目录；非空目录仅允许空目录或已有 NewEnv 安装；bootstrap 缺失时按安装目录自动重建 | T-INSTALL-ROOT-03/04/05/06、T-DISK-03 | 待验证 |
| R-18 | Legacy PHP 5.6/7.4 和 Python 2.7.18 为 EOL 版本，存在未修复漏洞 | 高 | 高 | 用户在生产环境安装或暴露服务 | 标记 `channel: legacy`；安装时警告；文档建议隔离 VM/研究环境；不承诺安全更新；Python 2.7 额外提示需 VC++ 2008 x64 运行库（MSVCR90.dll） | T-INSTALL-PHP-LEGACY-01、T-INSTALL-PY-03/04 | 已接受 |
| R-19 | 镜像重新打包导致文件字节与官方不一致 | 中 | 高 | 下载完成但 SHA-256 不匹配，回退到慢源或安装失败 | 只收录与官方逐字节一致的镜像；下载前用 `Content-Length` / `Content-Range` 总大小比对；校验失败自动换源并在 UI 日志中显示原因 | T-NET-05/07/08 | 已发现并修正（华为云/npmmirror Python） |
| R-20 | Nginx Windows 版为官方测试用途，无参数运行会启动服务；阶段 B 由 NewEnv 托管启停 | 低 | 中 | 用户误以为运行时与系统服务一致；删除时进程占用 | 文档与 UI 明确进程由 NewEnv Job Object 托管、不注册系统服务；站点配置仅改受控 include 标记块，写前备份；卸载走通用占用流程 | T-UNINSTALL-NGINX-01、发布文档 | 已接受 |
| R-21 | Nginx legacy 版本（1.0.15–1.28.3）已 EOL，可能存在未修复漏洞 | 高 | 高 | 用户在生产或暴露服务时使用旧版本 | 标记 `channel: legacy`；安装时提示；文档建议仅用于兼容/研究，不承诺安全更新 | T-INSTALL-NGINX-01、发布文档 | 已接受 |
| R-22 | 手动复制时误用其他版本的数据或遗漏凭据 | 中 | 高 | 无法启动或登录 | 按完整版本分目录，迁移前停库备份，按原版本复制数据和配置 | [迁移说明](../03-ux/mariadb.md) | 持续关注 |
| R-23 | PostgreSQL 只有 EDB 单源，无国内镜像；且依赖系统 VC++，包内不自带 | 高 | 高 | 国内下载慢或中断；缺运行库时 smoke check 失败并回滚 | 下载支持续传；smoke check 失败提示安装最新 VC++ v14（2015-2026）x64；文档标注单源限制，不承诺镜像回退 | T-INSTALL-POSTGRES-01、T-UNINSTALL-POSTGRES-01 | 已接受 |
| R-24 | Node.js 的 `npm i -g` 全局包落在版本目录内，卸载版本会连带删除；Node 25+ 不再自带 corepack | 中 | 中 | 用户升级/删除版本后全局 CLI 突然消失；找不到 corepack | 文档明确全局包随版本删除、不自动迁移；corepack 需自行 `npm i -g corepack`；不 shim corepack | T-INSTALL-NODEJS-01、T-UNINSTALL-NODEJS-01、发布文档 | 已接受 |
| R-25 | 系统已装 Node 时，`C:\Program Files\nodejs` 的 `npm.cmd` 可能与 NewEnv 的 `npm.exe` 争抢 PATH 顺序 | 中 | 低 | cmd 下执行到旧 npm，版本与预期不符 | 安装流程把 NewEnv `bin` 前置到用户 PATH；文档提示 `where npm` 自查 | T-SWITCH-NODEJS-01、发布文档 | 已接受 |
| R-26 | MySQL 5.x 依赖系统 VC++ 运行库（5.5/5.6 需 2012，5.7 需 2013），包内不自带 | 高 | 中 | smoke check 失败；旧版 Windows 上缺 DLL 弹出系统错误框阻塞安装线程 | 按版本给出准确运行库提示；smoke check 前设置 `SetThreadErrorMode` 抑制子进程错误框；VM 预装对应运行库 | T-INSTALL-MYSQL-01、发布文档 | 已接受 |
| R-27 | Nginx 站点配置写入受控 include 或生成站点 `.conf` 失败，导致 `nginx -t` 校验不通过 | 中 | 高 | 站点无法加载；全局 `nginx.conf` 被破坏；启用状态与磁盘不一致 | 只修改受控 include 标记块；写前备份 `nginx.conf`；先写配置再执行 `nginx -t`，失败回滚站点文件、`enabled.conf` 与 `nginx.conf`；错误弹窗展示完整输出 | T-SITE-01、phase-a-vm-checklist | 缓解中 |
| R-28 | 阶段 B 进程管理误杀无关进程、端口竞态或遗留孤儿进程 | 中 | 高 | 占用错误端口；NewEnv 崩溃后残留 Nginx/php-cgi；误终止其它进程 | Windows Job Object（KILL_ON_JOB_CLOSE）+ 进程树终止；停止前校验 PID 与可执行路径；php-cgi 启动前检查端口并启动后确认监听，失败不改持久化端口；不回滚时明确提示；真实 Nginx/php-cgi 冒烟验证并完成 VM 验证 | T-SITE-04、phase-b-vm-checklist | 已验证通过 |
| R-29 | 数据库凭据保存在本地明文配置 | 中 | 高 | 排障或备份时泄露密码 | 分享前移除凭据，发布前评估存储保护 | MySQL、MariaDB 配置和错误日志 | 待处理 |
| R-30 | 站点级 PHP 配置生成错误或所选扩展与当前 PHP 版本不匹配，导致站点 php-cgi 启动失败或配置丢失 | 中 | 中 | 页面 500、扩展未加载、保存失败 | 生成前校验大小/时区/扩展可用性；用对应版本 `php.exe` 预检生成配置和模块加载；写入失败回滚旧 `php.ini` 并尝试恢复旧 php-cgi；旧站点未保存前继续继承版本 `php.ini`；不自动下载 PECL 扩展 | T-SITE-05 | 缓解中 |
| R-31 | Maven/Composer 依赖的 Java/PHP 未启用或版本不满足，导致 `mvn`/`composer` 无法运行 | 中 | 中 | 执行命令提示缺少 Java/PHP 或 PHP 版本不兼容 | UI 在开发工具页提示需先安装并启用对应运行时；启用 Maven/Composer 前检查 active Java/PHP；shim 再次检查并给出明确错误；文档标注 Java 8+ 与旧 PHP 使用 Composer 2.2.9 | T-INSTALL-MAVEN-01、T-INSTALL-COMPOSER-01 | 已缓解 |
| R-32 | 包管理器镜像通过 -s/COMPOSER_HOME 覆盖用户已有全局配置或认证信息 | 中 | 中 | Maven 个人 settings.xml 不生效；Composer 私有仓库认证丢失 | pip/npm 使用镜像环境变量而非替换用户配置文件；Maven 仅生成 `mirrorOf=central` 的独立 settings；Composer 定向保存 `COMPOSER_AUTH`；关闭镜像时移除生成文件；文档说明仅对 NewEnv shim 生效及限制 | T-MIRROR-01 | 缓解中 |

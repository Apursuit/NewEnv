<p align="center">
  <img src="assets/newenv.png" width="112" alt="NewEnv logo" />
</p>

<h1 align="center">NewEnv</h1>

<p align="center">
  <strong>基于 Rust 与 GPUI 的轻量级 Windows 本地开发环境管理器</strong>
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-orange?logo=rust&logoColor=white" />
  <img alt="GPUI" src="https://img.shields.io/badge/UI-GPUI-blue" />
  <img alt="Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D4?logo=windows&logoColor=white" />
  <img alt="MIT License" src="https://img.shields.io/badge/License-MIT-green" />
</p>

NewEnv 帮助 Windows 开发者在本地安装、切换和管理 **Python、Node.js、Java、Go、PHP** 等开发运行时，同时管理 **Nginx、Caddy、Tomcat** 站点和 **MySQL、MariaDB、PostgreSQL** 数据库。

它使用 **Rust + GPUI** 原生构建，不依赖 Electron 或 WebView，不捆绑运行时，不注册 Windows 服务；所有功能都在用户权限范围内完成，开发环境集中保存在一个可自定义的目录中。

## 核心亮点

- **Rust + GPUI 原生桌面**：原生编译、单进程桌面应用，不引入浏览器内核或额外常驻进程。
- **轻量低占用**：安装包只携带桌面程序、CLI、图标和许可文件，不捆绑运行时；运行时按需下载、服务按需启停，不使用时不会常驻后台。
- **热门运行时多版本共存**：Python、Node.js、Java、Go、PHP 等可同时安装多个版本，由用户显式启用和切换。
- **网站与数据库一站式管理**：内置 Nginx、Caddy、Tomcat 站点管理，以及 MySQL、MariaDB、PostgreSQL 本地实例管理。
- **普通权限、单一目录**：默认安装到 `%LOCALAPPDATA%\NewEnv`，程序、运行时、数据库、配置和日志统一保存在该目录。
- **可控、可追溯**：用户 PATH 和 `JAVA_HOME` 接管可恢复；下载使用内置清单、多源测速、断点续传和 SHA-256 校验。

> NewEnv 本身保持轻量；实际资源占用取决于用户安装并正在运行的运行时、网站服务和数据库。

## 界面预览

<p align="center">
  <img src="assets/img/light.png" width="49%" alt="NewEnv 概览（浅色主题）" />
  <img src="assets/img/dark.png" width="49%" alt="NewEnv 概览（深色主题）" />
</p>
<p align="center">
  <sub>概览：浅色 / 深色主题</sub>
</p>

<p align="center">
  <img src="assets/img/env.png" width="49%" alt="NewEnv 环境管理（含 Maven、Composer 开发工具）" />
  <img src="assets/img/setting.png" width="49%" alt="NewEnv 设置页面（含包管理器国内镜像加速）" />
</p>
<p align="center">
  <sub>环境管理与设置：支持 Maven / Composer 及包管理器国内镜像加速</sub>
</p>

<p align="center">
  <img src="assets/img/download.png" width="49%" alt="NewEnv 下载管理" />
  <img src="assets/img/log.png" width="49%" alt="NewEnv 日志" />
</p>
<p align="center">
  <sub>下载管理与日志</sub>
</p>

<p align="center">
  <img src="assets/img/site.png" width="49%" alt="NewEnv 网站管理" />
  <img src="assets/img/database.png" width="49%" alt="NewEnv 数据库管理" />
</p>
<p align="center">
  <sub>网站管理与数据库管理</sub>
</p>

<p align="center">
  <img src="assets/img/about.png" width="49%" alt="NewEnv 关于页面" />
</p>
<p align="center">
  <sub>关于页面</sub>
</p>

## 支持的运行时

| 类别 | 支持 |
| --- | --- |
| 语言运行时 | **Python、Node.js（含 npm/npx）、Java（Temurin）、Go、PHP、LLVM MinGW** |
| 开发工具 | **Maven、Composer**（在「环境 → 开发工具」安装和管理） |
| Web 服务 | **Nginx、Caddy、Tomcat** |
| 数据库 | **MySQL、MariaDB、PostgreSQL** |
| 命令行工具 | **SQLite**（仅在「环境」页安装和管理） |

- 可安装的具体版本以内置清单 [assets/manifests/manifest.json](assets/manifests/manifest.json) 为准。
- Python 3.11.9–3.15.3 使用 `standalone-x64`（基于 python-build-standalone 的 `install_only_stripped`，包含 pip/venv/ensurepip、完整标准库、头文件与 Tcl/Tk）；Python 2.7.18 保留 legacy NuGet 版本（`nuget-x64`，包含旧版 pip，不提供标准库 venv，需要 VC++ 2008 x64 运行库）。
- Python 的 `python` / `python3` 与 `pip` / `pip3` 命令由 NewEnv shim 转发到当前启用的版本；通过 pip 安装的第三方 `Scripts` `.exe` 命令会自动生成动态 shim（`pytest`、`black` 等可直接运行）；项目 `.venv` 与其他 `.cmd`/`.bat` 脚本不纳入动态 shim。
- Maven（5 个版本）与 Composer（10 个版本，含 legacy 2.2.9）支持多版本安装、启用和卸载；`mvn` 通过 `cmd.exe` 启动并自动使用当前启用的 Java，`composer` 由当前启用的 PHP 执行 `composer.phar`。
- 「设置 → 包管理器加速」提供 pip、npm、Maven、Composer 的多个国内镜像预设，通过 NewEnv shim 注入配置：pip 使用 `PIP_INDEX_URL`，npm 使用 `npm_config_registry`，Maven 通过 `-s` 加载生成的 `config/mirrors/maven-settings.xml`，Composer 使用独立的 `COMPOSER_HOME` 并尽量保留原有 `COMPOSER_AUTH`。
- 标记为 `legacy` 的版本为 EOL 历史版本，仅建议用于兼容或研究环境，不承诺安全更新。
- 运行时**不会随 NewEnv 捆绑分发**，而是在用户需要时从官方源、镜像源或 GitHub 加速代理下载，并继续适用各自的许可证。

## 功能概览

### 环境管理

- 多版本共存、显式启用、停用和卸载；安装完成后不会自动启用。
- 运行时列表来自内置清单，离线时仍可查看已安装版本和可用版本。
- 删除当前版本前要求选择替代版本或明确停用，避免留下悬空配置。

### 下载管理

- 内置 manifest 驱动，支持官方源与国内镜像源。
- 多源测速、失败自动回退、断点续传和本地缓存。
- 下载与解压完成后校验大小和 SHA-256，校验失败不会写入安装记录。
- 下载任务历史、进度、速度和来源可在「下载管理」页查看；已完成且仍安装的任务可直接启用，当前启用版本显示「已启用」，不会自动启用或额外弹窗确认。

### 网站管理

- Nginx 与 Caddy 支持创建、编辑、启用/禁用和删除站点。
- 支持静态站点和 PHP 站点，PHP 通过独立 FastCGI 端口运行。
- Nginx 站点编辑弹窗提供「基础信息 / PHP配置」标签页；启用 PHP 后可配置站点独立 `php.ini` 常用参数和扩展（自动发现当前 PHP 版本 `ext\php_*.dll`），保存前校验并支持失败回滚。
- Nginx 保存前执行 `nginx -t` 校验，失败时回滚配置。
- Tomcat 使用全局启用的 Java，支持启动、重启和停止。
- hosts 文件不会被自动修改；需要时由用户主动打开编辑器手动编辑。

### 数据库管理

- MySQL、MariaDB、PostgreSQL 支持初始化、启停、创建/删除数据库、用户管理和端口/监听地址配置。
- 每个引擎按完整版本隔离数据、配置、凭据和日志；切换版本不会迁移数据。
- 数据库服务仅在用户启动时运行，退出 NewEnv 时统一停止。
- SQLite 作为命令行工具在「环境」页管理，不提供数据库页服务管理。

### 设置与诊断

- 管理用户 PATH：只添加或移除 NewEnv 的 `bin` 条目，不修改系统 PATH。
- 管理下载缓存：支持启用/禁用缓存、查看缓存大小和清理缓存。
- 包管理器加速：为 pip、npm、Maven、Composer 选择国内镜像预设，通过 NewEnv shim 自动应用。
- 检测 VC++ 2012 / 2013 / 2015–2026 x64 运行库状态；2015–2026 校验 `vcruntime140.dll` 版本不低于 14.51，缺失或过旧时提供官方下载/更新入口。
- 提供应用日志、错误日志、运行指标和只读应用信息页面。
- Java 启用时会备份并接管用户级 `JAVA_HOME`，停用或卸载时按规则恢复。

## 安装

### 系统要求

- Windows 10 22H2 及以上，或 Windows 11
- x64 架构
- 普通用户权限即可，不需要管理员权限

### 安装包

从 [GitHub Releases](https://github.com/Apursuit/NewEnv/releases) 下载 `NewEnv_x64_setup.exe` 并运行。

安装过程：

1. 选择安装目录，默认 `%LOCALAPPDATA%\NewEnv`；
2. 默认勾选“加入用户 PATH”和“创建桌面快捷方式”，可以按需取消；
3. 安装器只放入 `newenv-app.exe`、`newenv.exe`、图标和许可文件；
4. 首次打开 GUI 时自动初始化当前安装目录，写入 `bootstrap.json`、创建目录结构并复制 CLI 到 `bin\newenv.exe`；如果安装时勾选了 PATH，会在首次启动时加入用户 PATH。

> 安装器不会初始化运行时，也不会修改 hosts 或防火墙。除用户主动打开 hosts 编辑器等显式提权操作外，日常安装和使用不需要管理员权限。

### 升级

覆盖安装新版本安装包即可升级程序文件，NewEnv 会保留安装目录中的运行时、数据库数据、配置和日志，并同步更新 `bin\newenv.exe` 和已启用运行时的 shim。

## 快速开始

1. 安装并首次打开 NewEnv；
2. 进入「环境」，选择运行时和版本进行安装；
3. 安装完成后点击「启用」，新打开终端后即可通过 shim 使用；
4. 按需安装 Nginx、Caddy、Tomcat 或数据库运行时；
5. 在「网站」创建站点，在「数据库」初始化并启动本地数据库。

也可以使用 CLI 管理同一套环境：

```powershell
newenv doctor
newenv list
newenv install python <version>
newenv use python <version>
newenv config show
```

启用运行时后，`<安装目录>\bin` 中会生成 `python.exe`、`node.exe`、`java.exe` 等 shim；在新增该目录到用户 PATH 并打开新终端后，可以直接在终端中运行对应命令。

## 数据位置与卸载

程序、运行时、缓存、配置、数据库数据和日志共用同一个安装目录：

```text
<install_root>\
├── newenv-app.exe            # 桌面程序
├── newenv.exe                # CLI
├── newenv.ico                # 应用图标
├── bootstrap.json            # 安装根目录引导信息
├── LICENSE
├── THIRD-PARTY-NOTICES.txt
├── licenses\                 # 第三方许可证与来源清单
├── bin\                      # PATH 唯一入口：CLI 与运行时 shim
├── versions\                 # 已安装的运行时
├── cache\                    # 下载缓存与临时文件
├── config\                   # state.json、站点配置、数据库配置等
├── data\                     # 数据库数据文件
└── logs\                     # 应用日志、错误日志和服务日志
```

需要注意：

- **本地数据库配置包含明文凭据**。分享日志、截图或配置前，请移除密码和令牌。
- 数据库按引擎和完整版本隔离；在应用内卸载某个数据库版本会保留对应数据，但切换版本不会自动迁移数据。
- **卸载 NewEnv 程序会永久删除整个安装目录中的数据库数据、运行时、配置和日志，无法恢复。** 请在卸载前自行备份需要保留的数据。
- 卸载时会移除 NewEnv 添加的用户 PATH 条目，并在当前值仍由 NewEnv 接管时恢复 `JAVA_HOME`。
- 为避免误删数据，卸载器会拒绝静默卸载，并要求用户在界面中明确确认。

## 从源码构建

### 环境要求

- Rust 工具链：`stable-x86_64-pc-windows-gnu`
- 桌面端依赖固定 `gpui-kit = "=0.13.0"`
- 构建安装包需要 [Inno Setup 6](https://jrsoftware.org/isinfo.php)

### 构建

```powershell
cargo build --release --workspace -j 1
```

构建产物位于 `target\release`：

- `newenv-app.exe`：桌面程序
- `newenv.exe`：CLI

将两者放在同一目录即可直接运行；首次打开 `newenv-app.exe` 会自动初始化所在目录。也可以先用 CLI 初始化：

```powershell
.\newenv.exe init --path skip
.\newenv-app.exe
```

### 测试

```powershell
cargo test --workspace -j 1
```

### 制作安装包

```powershell
pwsh -File scripts\package.ps1
```

脚本会执行 Release 构建、收集分发文件并调用 Inno Setup，输出：

```text
dist\NewEnv_x64_setup.exe
```

## 项目结构

```text
crates/
├── newenv-app    # GPUI 桌面应用
├── newenv-cli    # CLI 与 shim 命令分发
├── newenv-core   # 清单、下载、安装、运行时、网站和数据库核心逻辑
└── newenv-shim   # 独立 shim 工程入口
installer/        # Inno Setup 安装器工程
scripts/          # 构建与打包脚本
assets/           # 图标、Logo、界面截图和内置 manifest
docs/             # 产品、架构、交互、质量与决策文档
```

> 内部 crate 目录、包名和类型名同样使用 NewEnv / `newenv-*` 命名，与对外产品保持一致。

## 文档导航

| 想了解 | 文档 |
| --- | --- |
| 当前产品范围与边界 | [PROJECT.md](PROJECT.md) |
| 文档总导航 | [docs/00-index.md](docs/00-index.md) |
| 架构与文件归属 | [docs/02-architecture/overview.md](docs/02-architecture/overview.md) |
| 按现象定位代码 | [docs/02-architecture/project-structure.md](docs/02-architecture/project-structure.md) |
| 清单与下载规则 | [docs/02-architecture/manifest.md](docs/02-architecture/manifest.md) |
| 运行时适配说明 | [docs/02-architecture/runtime-adapters.md](docs/02-architecture/runtime-adapters.md) |
| 界面交互流程 | [docs/03-ux/flows.md](docs/03-ux/flows.md) |
| 测试与验收矩阵 | [docs/04-quality/test-matrix.md](docs/04-quality/test-matrix.md) |
| 风险登记 | [docs/04-quality/risks.md](docs/04-quality/risks.md) |
| 路线图与待验证项 | [docs/05-roadmap.md](docs/05-roadmap.md) |
| 架构决策记录 | [docs/adr/](docs/adr/) |

## 许可证与第三方声明

- NewEnv 自有代码采用 [MIT License](LICENSE)，版权归 Apursuit 所有。
- 第三方依赖、图标和商标声明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。
- 依赖到许可证文本的完整映射见 [licenses/INDEX.txt](licenses/INDEX.txt)，许可证文本位于 [licenses/texts/](licenses/texts/)。
- 运行时由用户从官方或镜像按需下载，其许可证由对应项目提供；NewEnv 不重新分发运行时。
- 第三方名称和标识仅用于识别对应软件，不表示其权利人对 NewEnv 的赞助、认可或合作。

## 当前状态

NewEnv 目前处于早期公开版本阶段（0.1.0），优先支持 Windows x64 本地开发场景。欢迎通过 [GitHub Issues](https://github.com/Apursuit/NewEnv/issues) 反馈问题和建议。

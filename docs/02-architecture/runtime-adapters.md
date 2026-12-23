# 运行时适配器参考

改版本号、下载地址或校验值，先看[清单规则](manifest.md)。包内布局、命令和安装动作有变化时再查本页。各节中的版本和来源是当时的样例，实际清单见 [manifest.json](../../assets/manifests/manifest.json)。

## 按组件跳转

[PHP](#adapter-3) · [Python](#adapter-4) · [Go](#adapter-5) · [Java](#adapter-6) · [Nginx](#adapter-7) · [MariaDB](#adapter-8) · [PostgreSQL](#adapter-9) · [Node.js](#adapter-10) · [LLVM MinGW](#adapter-11) · [跨运行时事项](#adapter-12)

| 补充模块 | 入口 | 重点 |
| --- | --- | --- |
| MySQL | [运行层](../03-ux/mysql.md) | 5.5 / 5.6 使用包内模板，5.7 和 8.x 使用服务端初始化 |
| MariaDB | [运行层](../03-ux/mariadb.md) | 区分旧目录迁移和新版本初始化 |
| Tomcat | [运行层验收](../04-quality/tomcat-vm-checklist.md) | Java 版本、启动脚本与端口 |
| Caddy | [站点实现](../../crates/newenv-core/src/caddy_sites.rs) | 独立站点配置、PHP 进程、状态同步 |
| SQLite | [安装实现](../../crates/newenv-core/src/install.rs) | 核对压缩包根目录和 sqlite3 命令 |

## 安装接口

[RuntimeAdapter](../../crates/newenv-core/src/install.rs) 只对安装过程负责。按下面的顺序检查差异。

1. `id` 和 `artifact` 定位运行时与安装包。
2. `commands` 返回命令映射。同步核对 [capabilities.rs](../../crates/newenv-core/src/capabilities.rs) 和共享命令归属。
3. `post_install` 在临时目录执行内置动作。清单不提供任意脚本。
4. `smoke_check` 检查最小命令和版本。网站与数据库的初始化、启停另行验证。

<a id="adapter-3"></a>

## 3. PHP

### 3.1 来源

| 来源 | 地址 | 状态（2026-12-19 抽查） |
|---|---|---|
| 官方当前发布 | `https://downloads.php.net/~windows/releases/` | 可用，支持 Range（可续传） |
| 官方归档 | `https://downloads.php.net/~windows/releases/archives/` | 可用；旧补丁发布新补丁后会从 releases 移入 archives |
| 国内镜像 | 华为云 `/php/` 只有源码包，无 Windows zip | 不可用 |

结论：PHP 的 Windows 二进制没有稳定国内镜像，首期只保留官方源（manifest 使用 `downloads.php.net` 直链，避免 `windows.php.net` 跳转后 404）+ 断点续传 + 明确失败提示。PHP 在 2026-12-17 发布 8.6.1 / 8.5.14 / 8.4.29 后，8.6.0 / 8.5.13 / 8.4.28 已移入 archives；manifest 中这些版本及 legacy 版本统一直接指向 archives 路径。后续新版本即使 manifest 只写当前 `releases/...zip`，`php_artifact()` 也会自动追加对应的 `releases/archives/...zip` 作为 `official-archive` 兜底源，避免上游再次归档时 404。

### 3.2 变体

| 变体 | 说明 | 首期 |
|---|---|---|
| `nts-x64` | Non-Thread-Safe，CLI 默认 | 默认推荐 |
| `ts-x64` | Thread-Safe，通常配合 Apache | 可选 |
| x86 | 32 位 | 不支持 |

注意：PHP 版本与编译器版本（VS16/VS17）绑定，manifest 中直接使用官方实际文件名，不自行拼接。

### 3.3 压缩包布局

官方 zip 解压后文件直接位于根目录（无顶层目录），因此 `stripPrefix` 为空。

安装后目录应包含：

```text
php.exe
php.ini
ext\
php8ts.dll / php8.dll 等
```

### 3.4 安装后配置

1. 若 `php.ini` 不存在，复制 `php.ini-development` 为 `php.ini`；
2. 取消注释或追加 `extension_dir = "ext"` 以及 Composer/PHP CLI 常用扩展 `openssl`、`mbstring`、`zip`、`fileinfo`；已有用户自定义配置不会被覆盖；
3. 该版本目录下的 `php.ini` 继续作为 PHP CLI 和未启用站点独立配置时的共享默认配置；
4. 不修改用户全局 `PHPRC`；PHP CLI 默认查找可执行文件同目录的 `php.ini`；
5. 站点级配置（`newenv-core::php_site`）：站点 `php.config.managed=true` 时基于对应版本 `php.ini` 生成 `<install_root>\config\php\<site-id>\php.ini`，注释基础配置中被托管的扩展/常用项行并追加站点值，写入绝对 `extension_dir`、所选 `extension`/`zend_extension`；启动该站点 `php-cgi` 时将 `PHPRC` 指向站点配置目录；保存前执行字段校验和 `php.exe` 预检，失败回滚。

### 3.5 shim

| shim | 目标 | 环境变量 |
|---|---|---|
| `php.exe` | `php.exe` | 无（可选注入 `PHPRC` 指向版本目录） |
| `php-cgi.exe` | `php-cgi.exe` | 后续版本，首期可不提供 |

### 3.6 验证

```text
php -v
```

预期：输出包含安装的 PHP 版本（示例为 8.6.0）。

### 3.7 已知坑

- VC++ 运行库由用户自备；首期不检查。缺失时 `php.exe` 可能启动失败，按 smoke check 失败处理并提示查看日志。
- TS/NTS 扩展不能混用；扩展版本必须匹配 PHP 版本和线程模型。
- `php.ini` 放错位置会被静默忽略；需在“打开目录”中明确路径。
- 官方源在国内可能不可达；必须展示来源和失败原因，不能无限转圈。

### 3.8 Legacy 版本

- 首期 legacy 版本均为 NTS x64，取每个 minor 的最终 patch：
  - 5.5.38、5.6.40；
  - 7.0.33、7.1.33、7.2.34、7.3.33、7.4.33；
  - 8.0.30、8.1.34、8.2.36、8.3.37。
- 这些版本均为 EOL，不提供安全更新；标记 `channel: legacy`，安装时提示仅供兼容/研究，建议放在隔离 VM。
- 旧 VC++ 运行库由用户准备；NewEnv 不检查、不安装。缺少时 `php.exe` 可能启动失败，按 smoke check 失败处理并提示查看日志。
- 校验值全部来自官方 SHA-256，没有使用“首次下载后 pin”的弱信任值：
  - 5.5.38、5.6.40、7.0.33、7.1.33、7.2.34 使用官方历史 `sha256sum.txt`（Internet Archive 快照）；
  - 7.3.33 使用官方历史 `releases.json` 快照；
  - 7.4.33 及 8.x 使用当前官方 `releases.json` / `sha256sum.txt`。
  - 逐版本记录见 [php-legacy-checksums.md](../notes/php-legacy-checksums.md)。
- 运行库对应关系：
  - 5.5/5.6：VC++ 2012 x64（11.0.61030，`msvcr110.dll`）；
  - 7.0/7.1：VC++ 2015 x64；
  - 7.2–8.5：VC++ 2015–2022 x64 可覆盖；
  - 8.6：VS18/2026 构建，需要 VC++ 2015–2026（v14）x64 运行库 14.51 或更新版本；旧版 14.40 会出现 `VCRUNTIME140.dll ... is not compatible` 错误，设置页会显示“版本过旧”并给出最新版 Redistributable 下载入口。
- PHP 5.5/5.6 的 VC++ 2012 x64 官方入口：
  - 官方下载页：`https://www.microsoft.com/en-us/download/details.aspx?id=30679`
  - 直链：`https://download.microsoft.com/download/9/c/d/9cd480dc-0301-41b0-aaab-fe9ac1f60237/VSU4/vcredist_x64.exe`
  - 2026-12-11 观察：7,190,168 bytes，SHA-256 `cb5396cb100f7599114420bea82825500ccc26aa0a156d07758b6699656a7a0`，Authenticode 签名有效（Microsoft Corporation）。
  - 直链是微软 CDN 便利入口，不承诺永久不变；失效时应回到官方下载页，不静默安装运行库。
- Windows 自带 UCRT 和旧版 `msvcrt.dll`，但不保证预装所有版本的 VC++ Runtime；PHP 官方 Windows 构建动态链接对应版本的 VC++ Runtime，因此需要安装 Redistributable。这不是 PHP 特有的“闹脾气”，也不是 NewEnv 的 GNU 约束。

<a id="adapter-4"></a>

## 4. Python

**决策（2026-12-23 更新）**：Python 3 仅保留 **python-build-standalone** 提供 Windows x64 `install_only_stripped` 的版本：3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9（variant `standalone-x64`，`tar.gz`，`stripPrefix: "python/"`）。来源为 gh-proxy、npmmirror、南京大学镜像、兰州大学镜像与官方 GitHub Releases（覆盖见 4.1.1）。不再提供 `embeddable-x64` 与 Python 3.5–3.10 legacy 版本。Python 2.7.18 保留 PSF 官方 NuGet 包 `python2`（`nuget-x64`）。它提供 pip、venv、ensurepip、完整标准库、头文件、导入库与 Tcl/Tk，同时继续沿用归档解压、staging、smoke check 与原子重命名安装模型，不执行安装器、不写注册表。

官方安装包仍不作为默认或首期选项：它会写注册表、开始菜单/卸载项，并破坏 NewEnv 单一目录、事务式安装和干净卸载的模型。

### 4.1 发行方式

| 方案 | 绿色/单目录 | 运行时本体 | 来源 | 结论 |
|---|---|---|---|---|
| python-build-standalone `install_only_stripped` | 是 | CPython：pip/venv/ensurepip/头文件/Tcl/Tk；仅移除 PDB 调试符号 | 第三方构建（Astral）；gh-proxy + npmmirror + NJU/LZU + GitHub 官方 | **Python 3 唯一发行方式（`standalone-x64`）** |
| 官方 NuGet 包 | 是 | `python.exe` 可用；含标准库与旧版 pip，不含 venv | 是（PSF 发布） | **Python 2.7.18（`nuget-x64`，legacy）** |
| 官方安装包 | 否 | 完整 | 是 | 不采用（写注册表/卸载项，破坏单目录与事务安装） |

**D-03 说明**：Python 3 使用 python-build-standalone `install_only_stripped`；Python 2.7.18 使用官方 NuGet，需要用户自行安装 VC++ 2008 x64 运行库（MSVCR90.dll）。Python 3 的 smoke check 验证 `python -V`、`python -m pip --version` 与 `python -m venv --help`；Python 2.7.18 验证 `python -V` 与 `python -m pip --version`，不检查 venv。

### 4.1.1 stable standalone 资源（2026-12-23 WSL 下载核对）

| Python | Release tag | 字节数 | SHA-256 |
|---|---|---|---:|
| 3.15.3 | 20261215 | 24,898,044 | `54093039080d089b12c3f769ce81cbe7f5b1508de1b228acd9f336d5d41d01ae` |
| 3.14.11 | 20261215 | 23,771,439 | `2f672c11688b2da2978d8cdad544ae6b8260e015a913f0890b57855da0d7a69d` |
| 3.13.17 | 20261021 | 21,986,637 | `56cde3b1a1dcc36576753cb408ee0c3568d211baafa0eee40423adc147c480f2` |
| 3.12.10 | 20250529 | 21,172,386 | `ca22a9a9e64ecab6d0b5de7cdf8b679ccaa41e9def6aaa2b4aaa6bb23ec7aaba` |
| 3.11.9 | 20240814 | 25,072,044 | `8ac54a8d711ef0d49b62a2c3521c2d0403f1b221dc9d84c5f85fe48903e82523` |

- 文件名格式：`cpython-<version>+<tag>-x86_64-pc-windows-msvc-install_only_stripped.tar.gz`；
- 来源：`proxy`（`https://gh-proxy.com/https://github.com/astral-sh/python-build-standalone/releases/download/...`，priority 10，cn）、`npmmirror`（`https://cdn.npmmirror.com/binaries/python-build-standalone/...`，priority 20，cn，全部 5 个版本）、`nju`（`https://mirror.nju.edu.cn/github-release/astral-sh/python-build-standalone/...`，priority 30，cn，3.15.3 / 3.14.11 / 3.13.17）、`lzu`（`https://mirror.lzu.edu.cn/github-release/astral-sh/python-build-standalone/...`，priority 40，cn，3.15.3 / 3.14.11 / 3.13.17）与 `official`（GitHub Releases，priority 50，global）；
- 全部 5 个归档经 WSL 从 gh-proxy 下载并核对 SHA-256 与字节数；npmmirror 全部 5 个、NJU/LZU 对应 3 个版本也已逐一核对 SHA-256 与字节数一致；解压清单确认顶层 `python/`，仅普通文件、无符号链接、无 PDB、无 `._pth`，包含 `python.exe`、`python3.dll`、`Lib/site-packages/pip`、`Lib/venv`、`Lib/ensurepip`、`include/Python.h`、`libs/`、`tcl/`、`DLLs/_ssl.pyd`、`DLLs/_sqlite3.pyd` 和 `vcruntime140.dll`；
- 归档内 `Scripts/` 仅有占位文件 `.empty`，不包含 `Scripts\pip.exe`；pip 以模块形式存在。

### 4.1.2 Python 2.7.18 下载来源

| 来源 ID | 地址 | 状态 |
|---|---|---|
| `nuget` | `https://api.nuget.org/v3-flatcontainer/` | 官方 NuGet；`python2` 2.7.18 可用（实际跳转到 nuget.azure.cn） |
| `nuget-cn` | `https://nuget.azure.cn/v3-flatcontainer/` | 可用；`python2.2.7.18.nupkg` 与官方跳转结果逐字节一致 |

文件名：`python2.2.7.18.nupkg`（`stripPrefix: tools/`）。

### 4.2 压缩包布局

- NuGet `.nupkg` 本质是 zip，Python 位于 `tools/`，`stripPrefix: "tools/"`；解压时忽略 `tools/` 之外的包元数据（`_rels/`、`package/`、`*.nuspec`、`[Content_Types].xml`、`.signature.p7s`），其余条目仍严格要求匹配 `stripPrefix`；
- python-build-standalone `install_only_stripped` 为 `tar.gz`，顶层目录 `python/`，`stripPrefix: "python/"`；解压器拒绝绝对路径、`..`、符号链接/硬链接和非普通文件；
- 所有归档继续使用统一下载缓存、`.part` 断点续传、大小与 SHA-256 校验、staging 解压和原子重命名。

### 4.3 安装后配置与验证

1. 所有 Python 版本都执行 `python.exe -V`；
2. Python 3 还执行 `python.exe -m pip --version` 与 `python.exe -m venv --help`，并确保 `Scripts/` 目录存在；
3. Python 2.7.18 还执行 `python.exe -m pip --version`，不执行 venv 验证；
4. 不修改用户全局 `PYTHONHOME` / `PYTHONPATH`；Python shim 启动子进程时移除继承的 `PYTHONHOME`，避免宿主环境影响私有 standalone 运行时；`PYTHONPATH` 保持用户设置；
5. Python 2.7.18 仍需要 VC++ 2008 x64 运行库（MSVCR90.dll）；缺失时 smoke check 失败并给出提示。

### 4.4 shim

| shim | 目标 | 环境变量 |
|---|---|---|
| `python.exe` | 当前 active 版本的 `python.exe` | 无（移除 `PYTHONHOME`） |
| `python3.exe` | `python.exe` | Python 3 提供命令映射 |
| `pip.exe` | `python.exe -m pip` | Python 3 与 Python 2.7.18 提供命令映射 |
| `pip3.exe` | `python.exe -m pip` | 仅 Python 3 提供命令映射 |

- Python 3 版本按目录内 `python3.dll` 生成 `python` / `python3` 命令映射；Python 2.7.18 只有 `python` 映射；
- Python 版本（存在 `Lib/site-packages/pip`）在安装记录的 `commands` 中增加 `pip`，Python 3 额外增加 `pip3`，都指向 `python.exe`；shim 检测到命令名为 `pip`/`pip3` 时追加 `-m pip` 参数，因此升级 pip 后仍有效，也不需要生成 `.cmd` 包装器；
- active 版本不提供对应命令时给出通用提示，不再按发行方式区分提示文案；
- 第三方 `Scripts` 动态 shim：`refresh_python_script_shims()` 扫描所有已安装 Python 版本 `Scripts` 下的 `.exe`（归一化为小写命令名，跳过空白/非法名、静态保留命令与用户已有同名文件），在 `bin` 生成 `newenv.exe` 硬链接/副本，并把托管命令列表写入 `config/python-script-shims.json`（由 `util::lock`/`read_protected`/`write_protected` 保护）。动态命令是所有已安装 Python 版本的并集；执行时按 active 版本查找 `Scripts\<command>.exe`，active 版本没有对应包时给出明确错误。当前只支持 `.exe`，不处理 `.cmd`/`.bat`、`.ps1` 或项目 `.venv`；
- 刷新触发：NewEnv `pip`/`pip3` shim 退出后自动刷新；`python`/`python3` 检测到 `-m pip` / `-m ensurepip` 后自动刷新；`apply::reconcile`（启用/停用/卸载）、应用启动与安装 Python 后同步；不提供手动刷新入口，外部 IDE/`uv` 安装的包在下次启动 NewEnv 时同步。

### 4.5 已知坑

- Windows 自带“应用执行别名” `python.exe`（位于 `%LOCALAPPDATA%\Microsoft\WindowsApps`），PATH 顺序会导致运行到 Store 安装器；
- `py.exe` 启动器可能绕过 NewEnv 的 active 版本；
- Python 2.7.18 不提供 `python3` / `pip3`；
- 用户全局 `PYTHONHOME` / `PYTHONPATH` 会干扰；shim 已移除 `PYTHONHOME`，但用户显式设置的 `PYTHONPATH` 仍会生效；
- 安装路径过长可能触发路径限制；
- 部分安全软件会拦截新出现的 `python.exe`；
- Python 2.7.18（官方 NuGet 包）需要 VC++ 2008 x64 运行库（`MSVCR90.dll`）；缺失时 smoke check 失败并给出安装提示，NewEnv 不自动安装运行库；
- standalone Windows 归档不提供 `Scripts\pip.exe`，必须通过 `pip` shim 或 `python -m pip` 调用 pip；
- 第三方 pip 安装的 `Scripts` `.exe` 命令通过 `refresh_python_script_shims()` 动态接管；`.cmd`/`.bat` 等非 `.exe` 脚本不在范围内，可使用 `python -m ...` 或对应 `Scripts` 路径。

### 4.6 Python 2.7.18（legacy）

- manifest 的 Python 3：3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9，均只有 `standalone-x64`（channel stable）；
- Python 2.7.18：官方 NuGet 包 `python2` 2.7.18（`python2.2.7.18.nupkg`，11,528,291 bytes，SHA-256 `c8df5bd4c103f37a946e94f942a5625cdd84665ee160bbcc57af93857c892e22`，`stripPrefix: tools/`），标记 `channel: legacy`，包含旧版 pip 19.2.3 与 setuptools，不包含标准库 venv；提供 `python` 与 `pip` 命令映射，不提供 `python3` / `pip3`；
- Python 2.7.18 需要 VC++ 2008 x64 运行库（MSVCR90.dll）；缺失时 smoke check 失败并提示；
- Python 3.5–3.10 与 `embeddable-x64` 变体已从清单移除，仅保留可提供 `install_only_stripped` 的 Python 3 版本。

<a id="adapter-5"></a>

## 5. Go

### 5.1 来源

| 来源 ID | 地址 | 状态（2026-12-16 抽查） |
|---|---|---|
| `official` | `https://go.dev/dl/` | 可用，附 JSON 校验值 |
| `aliyun` | `https://mirrors.aliyun.com/golang/` | 可用，支持 Range；全部 9 个版本存在且 Content-Length 一致 |
| `nju` | `https://mirror.nju.edu.cn/golang/` | 可用，支持 Range；9 个版本已逐个下载并核对 SHA-256 全部匹配 |
| 官方中国站 | `https://golang.google.cn/dl/` | 只是 302 到 `dl.google.com`，不是真镜像，未收录 |

其他候选：USTC 本次验证环境返回 403、华为云返回 401、腾讯云/北外/浙大 404，暂未收录。

Go 的来源相对稳定，是首期最适合作为“闭环样板”的运行时。

MVP 使用 Go 官方 Windows amd64 zip，`stripPrefix: "go/"`：

| 版本 | 通道 | 文件 | 大小 (bytes) | SHA-256 |
|---|---|---|---|---|
| 1.27.5 | stable | `go1.27.5.windows-amd64.zip` | 79,174,232 | `d32fac0b088b92c35df5c230fd5e8a71f3b68c5196c5c53dd349cbcb989e1847` |
| 1.26.12 | stable | `go1.26.12.windows-amd64.zip` | 75,203,661 | `9c7ccefaccc9865cc5493fb02f6eddc053d45acbc6e86f30ab6c400613d7fcf4` |
| 1.25.14 | legacy | `go1.25.14.windows-amd64.zip` | 67,591,780 | `119044a92b3987c341cd6aebb256676dd4780d292f7b4e72a3e9976677841697` |
| 1.25.9 | legacy | `go1.25.9.windows-amd64.zip` | 67,474,128 | `a7a710e225467b34e9e09fb432b829c86c9b2da5821ee5418f7eb2e8ae1a22cc` |
| 1.24.13 | legacy | `go1.24.13.windows-amd64.zip` | 87,295,983 | `40b16bc8f00540a2cb02dff4de72b73e966fdd8d65f95e33d8e4080b48a2459a` |
| 1.23.12 | legacy | `go1.23.12.windows-amd64.zip` | 81,978,626 | `07c35866cdd864b81bb6f1cfbf25ac7f87ddc3a976ede1bf5112acbb12dfe6dc` |
| 1.22.12 | legacy | `go1.22.12.windows-amd64.zip` | 76,279,251 | `2ceda04074eac51f4b0b85a9fcca38bcd49daee24bed9ea1f29958a8e22673a6` |
| 1.21.13 | legacy | `go1.21.13.windows-amd64.zip` | 73,791,242 | `924655193634bfcdf7ec7a34589e0d73458741998a59e4155a929ce85f81af2d` |
| 1.20.14 | legacy | `go1.20.14.windows-amd64.zip` | 114,273,182 | `0e0d0190406ead891d94ecf00f961bb5cfa15ddd47499d2649f12eee80aee110` |

Go 官方只维护最近两个 minor，因此 1.25.x 及更早标为 `legacy`；保留已 VM 验证的 1.25.9，并补充 1.25.14 最新 patch 与 1.24–1.20 最终版；安装时会提示已不在支持期内。

### 5.2 变体

| 变体 | 说明 | 首期 |
|---|---|---|
| `amd64` | x64 | 默认 |
| `arm64` | ARM64 | 不支持 |

### 5.3 压缩包布局

官方 zip 有顶层 `go/` 目录，`stripPrefix: "go/"`。

### 5.4 环境变量

| 变量 | 处理 |
|---|---|
| `GOROOT` | shim 注入为当前版本目录；避免用户全局旧值干扰 |
| `GOPATH` | 不修改，沿用用户默认（通常是 `%USERPROFILE%\go`） |
| `GOTOOLCHAIN` | 不修改；由用户控制，NewEnv 不管理自动下载工具链 |
| `GOPROXY` | 不管理；属于模块代理，不是运行时安装 |

### 5.5 shim

| shim | 目标 | 环境变量 |
|---|---|---|
| `go.exe` | `bin\go.exe` | `GOROOT=<版本目录>` |
| `gofmt.exe` | `bin\gofmt.exe` | `GOROOT=<版本目录>` |

### 5.6 验证

```text
go version
go env GOROOT
```

预期：版本包含 `go1.<对应版本> windows/amd64`，`GOROOT` 等于 NewEnv 的版本目录。

### 5.7 已知坑

- 用户全局 `GOROOT` 指向旧版本会导致混乱；shim 必须覆盖；
- `GOTOOLCHAIN=auto` 可能触发工具链自动下载；这是用户的选择，NewEnv 不修改、不管理；
- 卸载后模块缓存（`GOPATH\pkg\mod`）仍存在，这是预期行为，不随运行时卸载删除；
- `go env -w` 写入用户级配置文件，NewEnv 不主动修改。

<a id="adapter-6"></a>

## 6. Java

**MVP 决策**：使用 Eclipse Temurin（Adoptium）JDK **11 / 17 / 21 / 25 LTS**、**27 / 26 非 LTS** 以及 **8u514-b01 / 8u512-b09 / 8u504-b01 / 8u502-b07 / 8u492-b09 / 8u482-b08** 的 x64 zip，安装 JDK 而非 JRE。Java 命令多，但都通过统一的 shim 目录暴露，不把 JDK `bin` 加入 PATH；JDK 8 缺少的命令按版本生成，不做无效声明。

### 6.1 来源

| 版本 | 文件 | 大小 (bytes) | SHA-256 |
|---|---|---|---|
| 27.0.1.1+4 | `OpenJDK27U-jdk_x64_windows_hotspot_27.0.1.1_4.zip` | 142,778,498 | `e3e9ac4d0f9213ae8b79021063bcfe3111aabf42b94b9a28e836fe75e719fd87` |
| 26.0.2.1+1 | `OpenJDK26U-jdk_x64_windows_hotspot_26.0.2.1_1.zip` | 144,393,579 | `cf914bf4cc6bf9cedcabec216165bafd10331c5b4d4f2e424b55f6a2e68a1cf5` |
| 25.0.5.1+2 | `OpenJDK25U-jdk_x64_windows_hotspot_25.0.5.1_2.zip` | 141,295,462 | `849d380ab0a64d9098e7d3a2de28beb73841c3b255c8284f019ccd8748c5eb5b` |
| 21.0.13.1+2 | `OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip` | 205,447,663 | `bbebea1469996b276683c9299c227b294f85c847039c82633218186a4ad4fbf2` |
| 17.0.21.1+2 | `OpenJDK17U-jdk_x64_windows_hotspot_17.0.21.1_2.zip` | 191,150,540 | `eafba0944f777abdc74d5aad16049c9b5a1275b6ce99e2939ba9f7f3e6f08c87` |
| 11.0.33.1+1 | `OpenJDK11U-jdk_x64_windows_hotspot_11.0.33.1_1.zip` | 199,546,220 | `e4018284a707cbf7b76ac0daaaa8cfad256fb3282a4b0c1d8b2da2e8f3d14fcb` |
| 8u514-b01 | `OpenJDK8U-jdk_x64_windows_hotspot_8u514b01.zip` | 106,534,452 | `c26f8d03fdebd096851fd1affedf1bffea065073931caa898ea4af64d06e8a47` |
| 8u512-b09 | `OpenJDK8U-jdk_x64_windows_hotspot_8u512b09.zip` | 106,490,535 | `20f248ddd600f900cd9b235d50d54cdb27e7b750f140d381176a7612c53663cd` |
| 8u504-b01 | `OpenJDK8U-jdk_x64_windows_hotspot_8u504b01.zip` | 106,457,258 | `ea43d46ede95b51e44a12c66711706cddc762e0a766c54bccea18954e902b2aa` |
| 8u502-b07 | `OpenJDK8U-jdk_x64_windows_hotspot_8u502b07.zip` | 106,454,869 | `3f193fe5e36409c564eb3b7668cb33cab96aa5879d9b284f25f8653e993b1c49` |
| 8u492-b09 | `OpenJDK8U-jdk_x64_windows_hotspot_8u492b09.zip` | 106,462,632 | `1e33881ea6bfc1c532e3eaad1c1de7777169c0c1333e2b880621e0e0a16073b2` |
| 8u482-b08 | `OpenJDK8U-jdk_x64_windows_hotspot_8u482b08.zip` | 106,448,448 | `51637ae41af1bce379a9d059109820864949c8d57ca302e0d502fcf329d33a72` |

| 来源 ID | 地址模式 | 状态（2026-12-18 全量核查） |
|---|---|---|
| `official` | `https://github.com/adoptium/temurin{feature}-binaries/releases/download/{release-tag}/` | 可用，支持 Range；官方 digest 与 manifest SHA-256 12/12 一致 |
| `proxy` | `https://gh-proxy.com/https://github.com/adoptium/temurin{feature}-binaries/releases/download/{release-tag}/` | 全部 12 个资产 Range 总长/魔数一致；8u504 全量下载 SHA-256 一致（1.3 MB/s） |
| `tuna` | `https://mirrors.tuna.tsinghua.edu.cn/Adoptium/{feature}/jdk/x64/windows/` | 仅保留各 feature 最新版本；8/11/17/21/25 全量下载校验通过（12–31 MB/s），26/27 无目录 |
| `lzu` | `https://mirror.lzu.edu.cn/adoptium/{feature}/jdk/x64/windows/` | 2026-12-18 新增；TUNA 同步布局，8/11/17/21/25 全量下载校验通过（10–37 MB/s），26/27 无目录 |
| `nju` | `https://mirror.nju.edu.cn/adoptium/{feature}/jdk/x64/windows/` | 2026-12-18 新增；8/11/17/21/25 全量下载校验通过（2.6–4 MB/s），26/27 无目录 |
| `ustc` | `https://mirrors.ustc.edu.cn/adoptium/releases/temurin{feature}-binaries/{release-tag}/` | 8 / 11 / 25 最新版可用（带 `.sha256.txt` 旁车，全量校验通过）；17 / 21 目录停留在 17.0.9 / 21.0.9，不收录 |

`release-tag` 以 manifest 为准，例如 `jdk-27.0.1.1+4`、`jdk-25.0.5.1+2`、`jdk-11.0.33.1+1`、`jdk8u514-b01`。

- 8u514、11、25：`tuna` + `lzu` + `nju` + `ustc` + `proxy` + `official`
- 17、21：`tuna` + `lzu` + `nju` + `proxy` + `official`
- 8u512、8u504、8u502、8u492、8u482：镜像站只保留 8u514 最新版，走 `proxy` + `official`
- 26、27：镜像站无目录，走 `proxy` + `official`；代理仅作传输通道，校验值仍取官方发布物

2026-12-18 核查记录：阿里云、搜狐、腾讯云、北外、上交、哈工大、重大、北理、吉大、大连理工、地大、西农、163 均未镜像 Adoptium；华为云 `/adoptium/` 是门户软 404（任意路径返回 HTML）、`/openjdk/` 为 2021 年停更的旧 AdoptOpenJDK 构建且目录不同，均不收录；备选 GitHub 代理（ghproxy.net / ghfast.top / mirror.ghproxy.com / moeyy / llkk / gitmirror / ghproxy.cc 等）实测仅 ghproxy.net 存活，但出现单资产返回 HTML、整包下载 9 KB/s 且截断的问题，不收录。所有新增镜像源先全量下载并按 manifest SHA-256 校验通过后才收录。

大小与 SHA-256 均以官方 Adoptium 发布物为准，镜像必须逐字节一致，否则安装时会校验失败并回退。

### 6.2 变体

| 变体 | 说明 | 首期 |
|---|---|---|
| `temurin-x64` | Eclipse Temurin JDK 8 / 11 / 17 / 21 / 25 / 26 / 27，x64 | 默认且唯一 |
| `temurin-x86` / `temurin-arm64` | 其他架构 | 不支持 |
| 其他 vendor | Oracle、Microsoft、Zulu、Corretto 等 | 不支持 |

### 6.3 压缩包布局

官方 zip 有各自版本的顶层目录，`stripPrefix` 指向该目录：

```text
jdk8u514-b01/
jdk8u512-b09/
jdk8u504-b01/
jdk8u502-b07/
jdk8u492-b09/
jdk8u482-b08/
jdk-11.0.33.1+1/
jdk-17.0.21.1+2/
jdk-21.0.13.1+2/
jdk-25.0.5.1+2/
jdk-26.0.2.1+1/
jdk-27.0.1.1+4/
```

安装后版本根目录直接包含 `bin\java.exe`、`bin\javac.exe`、`release` 等。

### 6.4 环境变量

| 变量 | 处理 |
|---|---|
| `JAVA_HOME` | 激活时写入用户级变量，指向 JDK **根目录**；首次接管前把原值（含“原本未设置”）记录到 `state.json` 的 `javaHome`；停用/卸载时仅当当前值仍指向被移除的 NewEnv JDK，才恢复备份或删除 |
| `PATH` | 不添加 JDK `bin`；`java`、`javac` 等命令通过 `<install_root>\bin` 的 shim 调用 |
| shim 启动环境 | 每次转发都显式设置 `JAVA_HOME=<版本根目录>`，避免用户会话中的旧值干扰 |
| `JDK_JAVA_OPTIONS` / `CLASSPATH` | 不修改，由用户控制 |
| Maven | 作为「环境 → 开发工具」独立管理；`mvn` shim 依赖已启用的 Java（见第 13 节） |
| Gradle | 不安装、不管理，由用户自行准备 |

若用户在本程序之外修改了 `JAVA_HOME`，后续停用/卸载不会强行覆盖，界面与 CLI 提示“未改动（已被外部修改）”。

### 6.5 shim

| shim | 目标 | 环境变量 |
|---|---|---|
| `java.exe`、`javac.exe`、`jar.exe`、`javadoc.exe`、`javap.exe`、`jshell.exe`、`jlink.exe`、`jmod.exe`、`keytool.exe`、`jdeps.exe`、`jcmd.exe`、`jconsole.exe`、`jdb.exe`、`jfr.exe`、`jmap.exe`、`jps.exe`、`jstack.exe`、`jstat.exe`、`jarsigner.exe`、`rmiregistry.exe`、`serialver.exe` | 对应版本目录下的 `bin\<命令>.exe` | `JAVA_HOME=<版本目录>` |

- 共 21 个 shim；shim 优先硬链接 `newenv.exe`，避免复制约 20 份。硬链接失败时回退为复制。
- 安装时按 `bin` 目录实际存在的文件生成该版本的 `commands`。JDK 8 只有 18 个命令，缺少 `jshell`、`jlink`、`jmod`；这些 shim 仍统一存在，但运行时会提示“当前版本不提供该命令”，不再报文件不存在。
- `javaw.exe` 需要 GUI-subsystem shim，首期不生成；需要时直接使用完整路径。
- 不创建 `gradle` 等生态工具 shim；`mvn` 由「环境 → 开发工具 → Maven」独立安装和生成，不在 JDK 安装流程中创建。

### 6.6 验证

```text
java -version
javac -version
```

`java -version` 输出到 stderr，属于正常行为；预期版本包含所选版本号（例如 `17.0.21.1` 或 `1.8.0_514`），`JAVA_HOME` 等于 NewEnv 的版本目录。安装时的 smoke check 只验证 JDK 运行时本体；Maven 的 smoke check 与 shim 启动验证见第 13 节。

### 6.7 已知坑

- 用户级 `JAVA_HOME` 是全局变量，会直接影响 IDE、构建工具和脚本；接管前必须备份并记录；CLI 提示，UI 不额外提示。
- 用户可能在 NewEnv 外部再次修改 `JAVA_HOME`；卸载时不能无条件恢复旧备份，否则会覆盖用户的新配置。
- 系统级 `JAVA_HOME` 不由 NewEnv 接管；若系统级值覆盖用户级值，需要用户自行处理。
- Java 进程可能长期占用 `bin\java.exe`，卸载时按文件占用流程提示关闭终端/IDE。
- 首期支持 JDK 8u514 / 8u512 / 8u504 / 8u502 / 8u492 / 8u482、11 / 17 / 21 / 25 LTS、26 / 27 (Temurin x64)；其他 vendor 与更早的 EOL 旧非 LTS 不在范围内。
- JDK 8 的命令集与 11+ 不同：没有 `jshell`、`jlink`、`jmod`；版本号使用 `8u514-b01` 形式，需要单独的排序规则。

<a id="adapter-7"></a>

## 7. Nginx

**MVP 决策**：使用 nginx.org 官方 Windows zip，收录 1.31.11（mainline）、1.30.9（stable）与 1.28.3–1.0.15 的 15 个最终 patch（legacy），共 17 个版本。运行时 adapter 只管理文件，不启动、停止或重载服务；站点配置（阶段 A）通过 `newenv-core::sites` 仅修改 `conf/nginx.conf` 的受控 include 标记块，不修改其它 Nginx 配置；阶段 B 运行层由 `newenv-core::site_runtime` 管理全局单 Nginx 实例与每站点 php-cgi（Job Object 生命周期、全局版本切换事务）。

### 7.1 来源

| 来源 ID | 地址 | 状态（2026-12-12 抽查） |
|---|---|---|
| `official` | `https://nginx.org/download/` | 可用，支持 Range |
| `huaweicloud` | `https://mirrors.huaweicloud.com/nginx/` | 17 个版本均返回 200；抽查 1.22.1、1.10.3、1.0.15 与官方逐字节一致 |
| 清华 / USTC / 阿里云 | `/nginx/` | 未提供 Windows zip（404/403），未收录 |

官方只提供 `.zip.asc` 签名，不提供 `.sha256`；manifest 中的 SHA-256 为下载后复算值，并已与华为云镜像逐字节比对。

### 7.2 变体

| 变体 | 说明 | 首期 |
|---|---|---|
| `windows-x64` | Windows 官方构建，x64 | 默认且唯一 |

### 7.3 压缩包布局

官方 zip 有顶层目录 `nginx-<version>/`，`stripPrefix` 指向该目录。安装后根目录包含：

```text
nginx.exe
conf\
html\
logs\
temp\
contrib\
docs\
```

### 7.4 环境变量与 shim

| 项 | 处理 |
|---|---|
| 环境变量 | 不注入；shim 仅转发进程和退出码 |
| shim | `nginx.exe`，目标 `nginx.exe` |
| 启停 | 网站页管理进程。直接执行无参数 nginx 命令会启动独立进程 |

### 7.5 验证

```text
nginx -v
```

输出到 stderr，退出码 0；预期包含安装的版本。`nginx -t` 可校验配置，但首期 smoke check 只用 `-v`。

### 7.6 已知坑

- 官方将 Windows 版标注为测试用途，性能与稳定性以官方说明为准；本程序只负责文件安装。
- 17 个版本的 `nginx.exe` 均只依赖系统 DLL（`KERNEL32` / `USER32` / `ADVAPI32` / `WS2_32` / `CRYPT32`，1.14.2 及更早另含 `GDI32`），不依赖 VC++ 运行库。
- 无参数运行会启动服务并占用端口；删除正在运行的版本时走通用文件占用流程，提示关闭进程后重试。
- 站点配置只修改 `conf/nginx.conf` 的受控 include 标记块；服务启停由网站运行层负责。

<a id="adapter-8"></a>

## 8. MariaDB

**MVP 决策**：使用 `archive.mariadb.org` 官方 Windows zip，收录 12.3.4（stable）与 11.8.10 / 11.4.14 / 10.11.20 / 10.6.28（LTS），共 5 个版本。安装仅管理文件，首次启动初始化，按完整版本独立保存数据和配置，不注册系统服务。

### 8.1 来源

| 来源 ID | 地址 | 状态（2026-12-12 抽查） |
|---|---|---|
| `official` | `https://archive.mariadb.org/` | 可用，支持 Range，但国内直连很慢 |
| `aliyun` | `https://mirrors.aliyun.com/mariadb/` | 可用，与官方 REST API 校验值一致 |
| 清华 / USTC | `/mariadb/` | 返回 200，未逐一复算，暂未收录 |
| 华为云 | `/mariadb/` | 404，未镜像该包 |

SHA-256 取自 MariaDB 官方 REST API（`downloads.mariadb.org/rest-api/mariadb/<version>/`），并与阿里云下载物逐字节比对。

### 8.2 变体

| 变体 | 说明 | 首期 |
|---|---|---|
| `windows-x64` | Windows 官方构建，x64 | 默认且唯一 |

### 8.3 压缩包布局

官方 zip 有顶层目录 `mariadb-<version>-winx64/`，`stripPrefix` 指向该目录。`bin\` 下包含客户端与服务端：

```text
bin\
  mariadb.exe
  mysql.exe
  mariadbd.exe
  mysqld.exe
  vcruntime140.dll
  vcruntime140_1.dll
  msvcp140.dll
  ...
```

包内自带 VC++ v14（2015-2022/2026 共用）运行库，解压后无需系统预装。

### 8.4 环境变量与 shim

| 项 | 处理 |
|---|---|
| 环境变量 | 不注入；shim 仅转发进程和退出码 |
| shim | 创建 `mariadb.exe`、`mysql.exe`、`mysqldump.exe`、`mysqladmin.exe`（客户端）。VM 实测 `bin` 内四个 exe 均存在（12.3.4 包内 51 个 exe） |
| 冲突 | `mysql`/`mysqldump`/`mysqladmin` 与 MySQL 运行时同名，归属见「跨运行时事项 → 共享命令名」 |
| 服务端 | `mariadbd.exe`、`mysqld.exe` 不创建 shim，避免误启动服务 |
| 数据目录 | 安装时不初始化。数据库页首次启动时在 `data/mariadb/<版本>/` 初始化 |

### 8.5 验证

```text
mariadb --version
```

输出到 stdout，退出码 0；预期包含安装的版本。

### 8.6 已知坑

- 依赖 VC++ v14（2015-2026，`VCRUNTIME140` / `VCRUNTIME140_1`），但包内已自带，缺失系统运行库时仍可启动。
- 首次启动由 NewEnv 调用 `mariadb-install-db`。旧目录的处理见[迁移说明](../03-ux/mariadb.md)。
- 12.3.4 为 stable 线，10.6 / 10.11 / 11.4 / 11.8 为 LTS；10.6 已接近 EOL，仅建议兼容场景使用。
- 卸载时若 `mysqld` 正在运行，目录占用走通用流程，提示关闭进程后重试。

<a id="adapter-9"></a>

## 9. PostgreSQL

**MVP 决策**：使用 EDB 官方 Windows binaries zip，收录 17.10 / 17.9 / 17.8 / 16.11 / 15.15，共 5 个版本。安装只解压和检查工具。首次启动由[数据库页面](../03-ux/postgresql.md)初始化，不注册 Windows 服务。

### 9.1 来源

| 来源 ID | 地址 | 状态（2026-12-12 抽查） |
|---|---|---|
| `official` | `https://get.enterprisedb.com/postgresql/` | 可用，支持 Range，国内直连较慢 |
| 清华 / USTC / 华为云 / 阿里云 / 腾讯云 / 网易 | `/postgresql/` | 只有源码、ODBC、pgAdmin、repos，**无 Windows binaries** |
| `ftp.postgresql.org/pub/binary/` | — | 目录为空 |

PostgreSQL 的 Windows 二进制由 EDB 构建和分发，社区镜像不同步。因此首期只有单源，没有回退；SHA-256 为下载后复算值。这是已知限制，已记录在风险登记中。

### 9.2 变体

| 变体 | 说明 | 首期 |
|---|---|---|
| `windows-x64` | EDB 官方构建，x64 | 默认且唯一 |

### 9.3 压缩包布局

官方 zip 有顶层目录 `pgsql/`，`stripPrefix` 指向该目录。`bin\` 下包含：

```text
bin\
  psql.exe
  pg_dump.exe
  pg_ctl.exe
  postgres.exe
  initdb.exe
  libpq.dll
  libintl-9.dll
  ...
```

包内**不自带** VC++ 运行库，`psql.exe` 依赖系统 `VCRUNTIME140` 与 UCRT。

### 9.4 环境变量与 shim

| 项 | 处理 |
|---|---|
| 环境变量 | 不注入；shim 仅转发进程和退出码 |
| shim | 只创建 `psql.exe`、`pg_dump.exe`（客户端） |
| 服务端 | `postgres.exe`、`pg_ctl.exe`、`initdb.exe` 不创建 shim，避免误启动服务或初始化数据目录 |
| 数据目录 | 安装时不运行 `initdb`，不生成 `data\` |

### 9.5 验证

```text
psql --version
```

输出到 stdout，退出码 0；预期包含安装的版本。

### 9.6 已知坑

- 依赖 VC++ v14（2015-2026）x64（`VCRUNTIME140`），包内不自带；缺失时 smoke check 失败并回滚，提示文案会说明需要安装运行库。
- 切换前先停止实例。卸载保留数据与配置。
- 单源 EDB，包约 320 MB，国内下载可能较慢；下载中断会续传，但不会自动换源。
- 15.x 的支持窗口临近结束，仅建议兼容场景使用。

<a id="adapter-10"></a>

## 10. Node.js

**MVP 决策**：使用 Node 官方 Windows zip，收录当前 LTS 26.15.0 / 24.24.0 / 22.24.0，以及 legacy LTS 最终版 20.20.2 / 18.20.8 / 16.20.2 / 14.21.3。只管理运行时文件，shim `node`、`npm`、`npx`。

### 10.1 来源

| 来源 ID | 地址 | 状态（2026-12-16 抽查） |
|---|---|---|
| `official` | `https://nodejs.org/dist/` | 可用，附 `SHASUMS256.txt` |
| `tuna` | `https://mirrors.tuna.tsinghua.edu.cn/nodejs-release/` | 可用，7 个版本逐字节一致 |
| `tencent` | `https://mirrors.cloud.tencent.com/nodejs-release/` | 可用，7 个版本逐字节一致 |
| `nju` | `https://mirror.nju.edu.cn/nodejs-release/` | 可用，7 个版本逐字节一致 |
| `npmmirror` | `https://cdn.npmmirror.com/binaries/node/` | 可用，7 个版本逐字节一致 |
| `huaweicloud` | `https://mirrors.huaweicloud.com/nodejs/` | 26.15.0 与 20/18/16/14 逐字节一致；24.24.0 / 22.24.0 无文件，未收录 |

SHA-256 取自官方 `SHASUMS256.txt`，并已用 WSL 从上述镜像逐个下载比对全部 7 个版本的大小与 SHA-256。阿里云 `mirrors.aliyun.com/nodejs-release/` 存在但本次下载持续超时，未完成全量 SHA-256 核对，暂未加入；USTC 本次验证环境返回 403。

### 10.2 变体与布局

| 变体 | 说明 | 首期 |
|---|---|---|
| `windows-x64` | 官方构建，x64 | 默认且唯一 |

压缩包顶层为 `node-v<version>-win-x64/`，`stripPrefix` 指向该目录。根目录含：

```text
node.exe
npm / npm.cmd / npm.ps1
npx / npx.cmd / npx.ps1
node_modules\
  npm\
    bin\npm-cli.js
    bin\npx-cli.js
```

### 10.3 shim 设计

`node`、`npm`、`npx` 三个命令都使用 `newenv.exe` 物理副本作为 shim，**不生成 `.cmd`**。

转发规则：

| 命令 | state 中的相对路径 | 实际执行 |
|---|---|---|
| `node` | `node.exe` | `node.exe` |
| `npm` | `node_modules\npm\bin\npm-cli.js` | `node.exe npm-cli.js …` |
| `npx` | `node_modules\npm\bin\npx-cli.js` | `node.exe npx-cli.js …` |

`shim_target` 通过 `argv[0]` 的文件名匹配命令，`run_shim` 发现目标扩展名为 `.js` 时改用同目录 `node.exe` 执行。这样绕开了 `.cmd` 的中文路径编码、`cmd /c` 引号规则和切换版本时重写文件三类问题。

### 10.4 corepack

Node 25 起发行包不再内置 corepack：

- 26.x：**没有** `corepack.cmd` 与 `node_modules\corepack`；
- 24.x / 22.x：自带 corepack。

shim 按运行时静态声明，无法只对部分版本生效，因此首期不 shim `corepack`；需要时用户可 `npm i -g corepack` 或 `npx corepack`。

### 10.5 验证

```text
node --version
```

输出到 stdout，退出码 0。npm/npx 不在 smoke check 中执行（依赖用户配置），由 VM 手工验证 `npm -v` / `npx -v`。

### 10.6 已知坑

- `npm i -g` 的全局包默认落在版本目录内（prefix 指向该版本），卸载该 Node 版本会一并删除；跨版本不迁移。
- 若系统已安装 Node，`C:\Program Files\nodejs\npm.cmd` 若排在 NewEnv `bin` 之前，cmd 下可能先命中旧命令；需保证 NewEnv `bin` 在用户 PATH 前部。
- PowerShell 执行 `npm` 时按 `PATHEXT` 命中 `npm.exe`，不会执行发行包里的 `npm.ps1`；如需 ps1 行为，直接调用版本目录内的脚本。

<a id="adapter-11"></a>

## 11. LLVM MinGW

### 11.1 来源与布局

- 版本：`20261202` / `20261117` / `20261104` / `20261020` / `20261006` / `20260602`，UCRT x64；
- 包：`llvm-mingw-<tag>-ucrt-x86_64.zip`，顶层目录同名，解压后为 `bin/` `include/` `lib/` 与各架构子目录；
- SHA-256 取 GitHub asset 的 `digest` 字段，与官方页面展示值一致；不提供独立 `.sha256` 文件。

**下载源（三层，按 priority 升序探测）**：

| priority | 源 | 说明 |
|---|---|---|
| 10 | `gh-proxy.com` 拼接代理 | `https://gh-proxy.com/https://github.com/...zip`；实测 182 MB 用 85 秒 |
| 20 | 官方 GitHub | 代理失效或限速时的兜底 |
| 30 | 清华镜像 | 仅 `20260602` 在该目录存在；`mirror.tuna.tsinghua.edu.cn/qt/development_releases/prebuilt/mingw_64/` |

校验值一律取官方 digest，代理仅作传输通道——篡改会在校验阶段被拦截。实测证据：小文件 7 个代理逐字节一致；182 MB 包经 `gh-proxy.com` 下载后 SHA-256 与官方 `89853cee…f497158` 完全一致。此前「代理篡改」的判断实为网络截断导致的误判。

### 11.2 shim 命令

九个命令，全部位于 `bin\`：`clang`、`clang++`、`gcc`、`g++`、`cc`、`c++`、`c99`、`c11`、`mingw32-make`。

不 shim：

- `clang-23.exe`：真正的编译后端，由 `clang.exe` 内部调用，直接暴露会绕过 target 配置；
- 约 200 个交叉前缀工具（`x86_64-*` / `i686-*` / `armv7-*` / `aarch64-*` / `arm64ec-*`）：由无前缀 driver 内部调用，用户直接使用场景少；
- `lldb` / `clang-format` / `clang-tidy`：生命周期与编译器不同，第二期再评估。

### 11.3 为什么不需要环境变量

VM 实测（2026-12-13）确认：

- `clang -v -c` 输出的 `-resource-dir`、`-internal-isystem` 全部位于工具链目录树下；
- `gcc -v -c` 同样转发到工具链内的 `clang-23.exe`，路径自包含；
- `InstalledDir` 取 exe 模块路径而非 `argv[0]`，shim 转发不破坏路径推导；
- Windows DLL 加载顺序为「exe 所在目录优先于 PATH」，多版本共存不会串 DLL；
- 不设 `CPATH` / `LIBRARY_PATH` / `GCC_EXEC_PREFIX` 即可编译链接运行。

因此不修改任何环境变量，只做 shim 转发即可。这些变量仅在用户项目有额外头文件/库目录时按需设置，不属于 NewEnv 职责。

### 11.4 运行时 DLL 投放

llvm-mingw 把 C++、pthread、OpenMP、sanitizer 运行时都以 DLL 形式放在 `bin` 下。用户编译的 exe 运行时需要它们，而 Windows 只搜索「exe 所在目录 → System32 → PATH」。因此激活版本时把运行时 DLL 投放进 `NewEnv\bin`（已在用户 PATH 最前），编译产物无需任何 PATH 手动配置即可运行。

| 项 | 规则 |
|---|---|
| 投放时机 | `newenv use llvm-mingw <ver>` 成功后；安装本身不投放（未激活不污染 `bin`） |
| 选择依据 | **排除名单**而非白名单：`bin` 下所有 `.dll` 除去工具链私有库 |
| 排除 | `libLLVM-*.dll`（带版本号后缀，前缀匹配）、`libclang-cpp.dll`、`liblldb.dll`、`libpython*`、`libffi-*` |
| 当前投放（20261202） | `libc++.dll`、`libunwind.dll`、`libwinpthread-1.dll`、`libomp.dll`、`libclang_rt.asan_dynamic-x86_64.dll` |
| 切换 | 先删旧集合再建新集合；集合每次从磁盘重算，结果只取决于当前 active 版本 |
| 清理 | 卸载最后一个 llvm-mingw 版本时删除；用户自行放入 `bin` 的其他文件不受影响 |
| 链接方式 | 硬链接优先，失败回退复制 |

注意 `libclang-cpp.dll` 必须精确匹配：写成 `libclang*` 通配会把运行时库 `libclang_rt.asan_dynamic-x86_64.dll` 一并排除，导致 `-fsanitize=address` 的程序缺 DLL。

已知限制：`bin` 里只有一份 DLL，跟随当前 active 版本。切换版本后运行旧版本编译的动态链接程序，可能加载到新 ABI 的运行时。这是 C/C++「切版本即重新编译」工作流下的可接受代价；对外分发仍建议 `-static`。

### 11.5 验证

smoke check 用 `clang --version`，输出到 stdout、退出码 0。UCRT 版本免 VC++ 运行库。

### 11.6 已知坑

- `gcc` / `g++` / `cc` / `c++` 是 llvm-mingw 提供的 Clang 兼容 wrapper，不是真 GCC；对普通构建脚本透明，但依赖 GCC 特有行为的场景需用户自行判断；
- 包内没有 `gdb`，调试器是 `lldb`；习惯 gdb 的用户需注意；
- 没有 `cmake`，需另行安装，不进首期范围；
- 编译产物默认动态链接 libc++/libunwind。本机运行靠 `NewEnv\bin` 的 DLL 投放解决；拷到其他机器需 `clang++ -static`。

<a id="adapter-12"></a>

## 12. 跨运行时事项

### 12.1 共享命令名

`mysql` / `mysqldump` / `mysqladmin` 由 MariaDB 与 MySQL 同时提供。归属由 `shim.rs` 的 `COMMAND_OWNERS` 表决定，**不再依赖运行时列表顺序**：

| 命令 | 归属优先级 |
|---|---|
| `mysql` | MySQL → MariaDB |
| `mysqldump` | MySQL → MariaDB |
| `mysqladmin` | MySQL → MariaDB |
| `mariadb` | MariaDB 独占（MySQL 不提供，无冲突） |

规则：

- shim 解析时，在**已激活**的提供者中按上表优先级选取；都未激活则按优先级给出提示；
- MySQL 优先是因为这些命令名源自 MySQL；MariaDB 用户始终可用独占的 `mariadb` 命令；
- 若两个运行时都未安装，shim 不存在，自然不冲突；
- 单元测试 `shim::tests::*` 固化该规则，防止回归。

### 12.2 架构检测

- 首期仅支持 `x86_64`；
- 检测到 ARM64 或其他架构时，明确提示“不支持”，不下载 x64 包强行运行。

### 12.3 运行库依赖

- PHP、MySQL 5.x 等依赖 Visual C++ 运行库；设置页做**只读检测**（System32 哨兵 DLL 优先、注册表为辅），缺失或版本过旧时提供官方下载/更新入口，NewEnv 不安装。
- 运行时仍可能因缺 DLL 启动失败，此时按 smoke check 失败处理，展示运行时自身错误和日志位置，不静默安装。

### 12.4 文件占用

- 卸载前尝试重命名版本目录，失败视为占用；
- 提示用户关闭终端、IDE、后台进程后重试；
- 不强制删除正在使用的文件。

### 12.5 启用与停用

安装与启用分离：安装后为「已安装未激活」，显式启用后才写入 `state.active`。

**停用**（`newenv unuse <runtime>` 或 UI 点击已启用的对勾）：

- 从 `state.active` 移除该运行时条目，不动任何已安装版本；
- **shim 保留**：之后执行 `php -v` 会提示「is installed but not active. Run `newenv use php <version>`」，比 `command not found` 更有指引性，也避免重建 shim；
- llvm-mingw 停用时**清除 `NewEnv\bin` 中投放的运行时 DLL**——那批 DLL 属于 active 版本，停用后没有归属；
- 再次启用同一版本即恢复。

### 12.6 卸载

- 非活动版本直接删除；
- 活动版本必须选择替代版本，或确认“卸载并停用该运行时”；停用时清空 active，不自动挑选其他版本；
- 同运行时仍有其他已安装版本时保留 shim；最后一个版本卸载后移除 shim；
- **共享命令名的 shim 在卸载时保留**：若另一提供者（如从 MariaDB 卸载时看 MySQL）仍已安装，`mysql` / `mysqldump` / `mysqladmin` 三个 shim 不删除，避免对方命令消失；
- Java 卸载时，若 `JAVA_HOME` 仍指向被卸载的 JDK，恢复首次接管前的备份值或删除；最后一个 Java 版本卸载后清理备份记录；
- 删除版本目录；
- 清理安装记录与 active 状态；
- 保留版本目录外的用户数据。版本目录内自行安装的文件会随版本一起删除；
- 不自动删除下载缓存，由用户显式清理。

### 12.7 包管理器与生态工具

- NewEnv 核心仍以运行时为本体；项目级 pip/venv 依赖、Go 工具链策略、Gradle 等由用户负责；
- Python 3 standalone 自带 pip/venv，NewEnv 提供 `python`/`python3`/`pip`/`pip3` shim，并自动接管第三方 `Scripts` 下的 `.exe` 命令；Node.js 随包的 npm 和 npx 提供 shim，用户自行管理全局包；
- 「环境 → 开发工具」提供 Maven 与 Composer 的安装、启用、停用、卸载与 shim；「设置 → 包管理器加速」提供 pip/npm/Maven/Composer 的镜像配置；
- 运行时或开发工具发行包自带其他工具时，按原样保留；项目依赖、虚拟环境和第三方库由用户自行负责。

### 12.8 下载注意事项

下载测速与回退规则见[清单与下载](manifest.md)。

- 探测结果只代表当前连接的前几百 KB，不代表整包稳定速度；
- 阿里云镜像对空 `User-Agent` 返回 403（`denied by UA ACL`），HTTP 客户端统一发送 `newenv/<version>`；
- 官方 embeddable zip 的 npmmirror 镜像曾与官方字节不一致；python-build-standalone 的 npmmirror/NJU/LZU 镜像已逐个核对 SHA-256 与大小一致；
- `go.dev` 对 Range 的支持不稳定，实现会退回整包下载；
- 不做并发分片下载，也不自动记忆历史测速结果。

## 13. Maven / Composer 开发工具

### 13.1 Maven

- 版本：3.10.3 / 3.9.16 / 3.9.15 / 3.9.13 / 3.8.8；variant `windows-x64`，Apache 官方 zip，`stripPrefix: "apache-maven-<version>/"`；
- 下载源：3.10.3 与 3.9.16 提供阿里云、腾讯云、华为云、清华 TUNA、南京大学、北外 BFSU、Apache dlcdn 与 archive；其余版本提供华为云与 Apache archive；
- 命令映射：`mvn` → `bin\mvn.cmd`；`run_shim` 通过 `cmd.exe /D /C` 启动，并设置 `JAVA_HOME` 为当前启用的 Java 版本根目录；未启用 Java 时返回明确错误；
- smoke check 检查 `bin\mvn.cmd` 与 `lib\*.jar` 布局，不要求安装阶段已有 Java；
- 支持独立启用/切换/卸载，卸载最后一个版本时清理 `mvn.exe` shim。

### 13.2 Composer

- 版本：2.11.4 / 2.9.8 / 2.9.7 / 2.9.6 / 2.9.5 / 2.9.4 / 2.8.6 / 2.8.1 / 2.8.0，以及 legacy 2.2.9（供旧 PHP 项目使用）；variant `phar`；
- 归档类型 `file`：`target: "composer.phar"`，下载缓存文件名为 `composer-<version>.phar`，避免不同版本缓存冲突；
- 下载源：`proxy`（gh-proxy GitHub release）与 `official`（getcomposer.org）；2.11.4 额外提供腾讯云镜像（已核对 SHA-256 一致）；
- 命令映射：`composer` → `composer.phar`；`run_shim` 由当前启用的 PHP 执行 `php.exe composer.phar ...`；未启用 PHP 时返回明确错误；
- smoke check 校验 `composer.phar` 存在且以 `<?php` 或 shebang 开头。

### 13.3 包管理器镜像加速

- 用户选择保存于 `<install_root>/config/mirrors.json`；设置页「包管理器加速」仅展示并修改该文件；
- 生成文件位于 `<install_root>/config/mirrors/`：`pip.ini`、`npmrc`、`maven-settings.xml`、`composer/config.json`；关闭镜像时移除对应生成文件；
- 预设：
  - pip：清华 TUNA、中科大 USTC、阿里云、腾讯云、华为云、北外 BFSU、南京大学；
  - npm：npmmirror、腾讯云、华为云；
  - Maven：阿里云、腾讯云、华为云（`mirrorOf: central`）；
  - Composer：阿里云、腾讯云、华为云；
- shim 应用：
  - pip/pip3 及 `python -m pip`：注入 `PIP_INDEX_URL`（不覆盖用户其他 pip 配置）；
  - npm/npx：注入 `npm_config_registry`（不替换用户 `~/.npmrc`，保留认证配置）；
  - Maven：`mvn` shim 自动追加 `-s <config/mirrors/maven-settings.xml>`；
  - Composer：设置独立 `COMPOSER_HOME=<config/mirrors/composer>`；若用户已有 `COMPOSER_AUTH` 则保留，否则尝试读取原 `COMPOSER_HOME/auth.json` 或 `%APPDATA%/Composer/auth.json` 并通过 `COMPOSER_AUTH` 传入；
- 范围限制：仅对通过 NewEnv shim 调用的命令生效；直接调用版本目录内可执行文件、IDE 自有终端或已激活的项目虚拟环境不会自动继承这些环境变量；项目级 `.npmrc`、`composer.json` 和私有仓库认证仍由用户管理。

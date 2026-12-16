# 运行时适配器

> 状态：草案（待评审）｜最后更新：2026-12-15｜适用阶段：首期（Phase 1）

## 1. 为什么需要适配器

PHP、Python、Go、Java 都能用“绿色压缩包”安装，但安装语义不同：

- PHP 需要区分 NTS/TS、生成 `php.ini`、可能依赖 VC++ 运行库；
- Python 需要选择发行方式，保证 `python.exe` 和目录布局可用；pip/venv 由用户负责；
- Go 解压即用，但需要 `GOROOT`；`GOTOOLCHAIN` / `GOPROXY` 由用户控制；
- Java 解压即用，但需要用户级 `JAVA_HOME`，且命令数量多，shim 需避免重复复制大文件。

因此：**manifest 描述数据，adapter 描述安装配方**。主流程（下载、校验、解压、记录、shim）保持统一，差异收敛在 adapter。adapter 和 manifest 都是 DevHub 内部实现，用户不需要提供或编辑。

## 2. 适配器契约

每个运行时实现同一组能力：

| 能力 | 说明 |
|---|---|
| `id` | `php` / `python` / `go` |
| `display_name` | 界面显示名 |
| `default_variant` | 默认推荐变体（如 PHP NTS x64） |
| `post_install` | 安装后内置动作，只允许注册过的动作 ID |
| `shim_entries` | 需要注册的运行时本体命令：文件名、目标相对路径、注入的环境变量；只有该运行时存在已安装版本时才创建 |
| `env` | 启动真实程序前设置/覆盖的环境变量 |
| `smoke_check` | 安装后最小验证命令与预期；只验证运行时本体，不验证 pip/venv 等包管理器 |
| `uninstall_cleanup` | 卸载时需要额外清理的内容 |
| `quirks` | 已知平台坑与检测项 |

> 运行时不包含包管理器 shim。pip/venv、Composer、npm 等由用户自行管理，DevHub 不创建对应入口。

> 运行时没有 active 版本时，shim 返回 `NotActive`，提示运行 `devhub use` 或在 DevHub 中选择版本；该运行时最后一个版本卸载后，移除对应 shim。

### 2.0 能力描述与选择/生效分离

- **静态能力表**（`devhub-core::capabilities`）：每个运行时声明默认变体、shim 命令、启用校验命令、shim 运行期环境变量（PHPRC/GOROOT/JAVA_HOME）、用户级环境变量接管（当前为 Java 的 `JAVA_HOME`）、是否投放共享 DLL（llvm-mingw）以及是否可设全局版本。命令表不再散落在各 adapter 与 `shim.rs` 的 match 中。
- **安装适配器**：只负责制品解析、安装后动作与 smoke check，不再承担启用/命令/环境逻辑。
- **选择**：`select_runtime` / `use_*` 校验已安装版本与能力后只写 `state.active`；`deactivate_runtime` 只移除 `state.active`。
- **生效**：`apply::reconcile` 根据 `installed`、`active` 与能力表统一应用用户环境变量接管/恢复、共享 DLL 投放/清理和过期 shim 清理；`state.json` 用 `envOwnership` 键值对记录每个接管变量的原值与托管值，旧的 `javaHome` 字段在读取时自动迁移。
- **shim 运行期**：CLI `run_shim` 从能力表读取需要注入的环境变量，不再按运行时写 if 分支。

### 2.1 内置 post-install 动作

首期只允许以下类型（具体 ID 在 M1 定义）：

- 从模板生成配置文件（如 `php-ini-development`）；
- 创建必要的空目录（如临时目录、扩展目录）；
- 写入运行时局部配置（不写注册表、不写用户全局配置）；
- 校验目录结构完整性。

禁止：

- 执行下载包内的脚本；
- 调用系统安装器；
- 修改系统环境变量；
- 联网执行额外脚本。

## 3. PHP

### 3.1 来源

| 来源 | 地址 | 状态（2026-12-11 抽查） |
|---|---|---|
| 官方 | `https://windows.php.net/downloads/releases/` | 可用，支持 Range（可续传） |
| 国内镜像 | 华为云 `/php/` 只有源码包，无 Windows zip | 不可用 |

结论：PHP 的 Windows 二进制没有稳定国内镜像，首期只保留官方源 + 断点续传 + 明确失败提示；不再因为“来源风险”考虑延期 PHP。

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

首期建议：

1. 若 `php.ini` 不存在，复制 `php.ini-development` 为 `php.ini`；
2. 保持 `extension_dir = "ext"`；
3. 默认不启用额外扩展，文档说明如何手动开启；
4. 不修改用户全局 `PHPRC`；PHP CLI 默认查找可执行文件同目录的 `php.ini`。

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
- 旧 VC++ 运行库由用户准备；DevHub 不检查、不安装。缺少时 `php.exe` 可能启动失败，按 smoke check 失败处理并提示查看日志。
- 校验值全部来自官方 SHA-256，没有使用“首次下载后 pin”的弱信任值：
  - 5.5.38、5.6.40、7.0.33、7.1.33、7.2.34 使用官方历史 `sha256sum.txt`（Internet Archive 快照）；
  - 7.3.33 使用官方历史 `releases.json` 快照；
  - 7.4.33 及 8.x 使用当前官方 `releases.json` / `sha256sum.txt`。
  - 逐版本记录见 [php-legacy-checksums.md](../notes/php-legacy-checksums.md)。
- 运行库对应关系：
  - 5.5/5.6：VC++ 2012 x64（11.0.61030，`msvcr110.dll`）；
  - 7.0/7.1：VC++ 2015 x64；
  - 7.2–8.5：VC++ 2015–2022 x64 可覆盖；
  - 8.6：VS18/2026 构建，可能需要更新的 VC++ 运行库，待 VM 验证。
- PHP 5.5/5.6 的 VC++ 2012 x64 官方入口：
  - 官方下载页：`https://www.microsoft.com/en-us/download/details.aspx?id=30679`
  - 直链：`https://download.microsoft.com/download/9/c/d/9cd480dc-0301-41b0-aaab-fe9ac1f60237/VSU4/vcredist_x64.exe`
  - 2026-12-11 观察：7,190,168 bytes，SHA-256 `cb5396cb100f7599114420bea82825500ccc26aa0a156d07758b6699656a7a0`，Authenticode 签名有效（Microsoft Corporation）。
  - 直链是微软 CDN 便利入口，不承诺永久不变；失效时应回到官方下载页，不静默安装运行库。
- Windows 自带 UCRT 和旧版 `msvcrt.dll`，但不保证预装所有版本的 VC++ Runtime；PHP 官方 Windows 构建动态链接对应版本的 VC++ Runtime，因此需要安装 Redistributable。这不是 PHP 特有的“闹脾气”，也不是 DevHub 的 GNU 约束。

## 4. Python

**MVP 决策**：Python 3 使用官方 Windows **embeddable zip**（manifest 含 stable 3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9，以及 legacy 3.10.11 / 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4），符合“绿色、解压即用、不管理 pip/venv”的范围。Python 2.7.18 官方不提供 embeddable zip，采用 Python Software Foundation 发布的官方 NuGet 包 `python2`（`.nupkg` 即 zip，`nuget-x64`，legacy）。python-build-standalone / 官方 MSI 安装包保留为后续评估。

### 4.1 发行方式候选

| 方案 | 绿色 | 运行时本体 | 官方来源 | 国内镜像 | 首期结论 |
|---|---|---|---|---|---|
| 官方 embeddable zip | 是 | `python.exe` 可用；不含包管理器 | 是 | TUNA 实测可用（3.5–3.15） | **Python 3 已选** |
| 官方 NuGet 包 | 是 | `python.exe` 可用；含标准库，不含包管理器 | 是（PSF 发布） | NuGet 官方 + nuget.azure.cn 实测可用 | **Python 2.7.18 已选** |
| python-build-standalone | 是 | `python.exe` 可用 | 第三方构建（Astral） | GitHub，需代理/镜像 | 后续候选 |
| 官方安装包 | 否 | 完整 | 是 | python.org | 首期排除 |

**D-03 说明**：Python 3 使用官方 embeddable 3.5.4–3.15.3（3.5–3.10 legacy，3.11–3.15 stable），Python 2.7.18 使用官方 NuGet 包 `python2`（legacy）；**不验证 pip/venv/ssl/sqlite3**，包管理器由用户负责；Python 2.7 需要用户自行安装 VC++ 2008 x64 运行库（MSVCR90.dll）。

### 4.1.1 下载来源

| 来源 ID | 地址 | 状态（2026-12-15 抽查） |
|---|---|---|
| `official` | `https://www.python.org/ftp/python/` | 可用（3.5.4–3.15.3 均有对应 embed zip；3.11.10+/3.12.11+/3.13.18 无 Windows 二进制） |
| `ustc` | `https://mirrors.ustc.edu.cn/python/` | 存量 Python 条目使用；本次验证环境返回 403，新增条目暂只用官方 + TUNA |
| `tuna` | `https://mirrors.tuna.tsinghua.edu.cn/python/` | 可用，支持 Range；3.5.4–3.15.3 全部存在（含 `embed-amd64` 与 `embeddable-amd64`） |
| `nuget` | `https://api.nuget.org/v3-flatcontainer/` | 官方 NuGet；`python2` 2.7.18 可用（实际跳转到 nuget.azure.cn） |
| `nuget-cn` | `https://nuget.azure.cn/v3-flatcontainer/` | 可用；`python2.2.7.18.nupkg` 与官方跳转结果逐字节一致 |
| `huaweicloud` | `https://mirrors.huaweicloud.com/python/` | 3.15.3 / 3.14.11 / 3.13.17 / 3.10.11 / 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4 逐字节一致；3.12.10 / 3.11.9 字节不一致，未收录 |
| `bfsu` | `https://mirrors.bfsu.edu.cn/python/` | 可用，支持 Range；3.5.4–3.15.3 全部逐字节一致 |
| `nju` | `https://mirror.nju.edu.cn/python/` | 可用，支持 Range；3.5.4–3.15.3 全部逐字节一致 |
| `aliyun` | `https://mirrors.aliyun.com/python-release/windows/` | 3.5.4–3.10.11 逐字节一致；3.11+ 只提供 `embed-amd64` 旧别名且字节与 `embeddable-amd64` 不一致，未收录 |

> 其他云商/门户：腾讯云 `https://mirrors.cloud.tencent.com/python/` 为空目录，网易 `mirrors.163.com/python/` 404，搜狐 `mirrors.sohu.com/python/` 403；均未收录。浙大 `mirrors.zju.edu.cn/python/` 目录存在但下载超时不稳定，暂未收录。USTC 存量条目保留，本次验证环境返回 403，新增条目未加 USTC。

文件名以 manifest 为准（3.5.4–3.10.11 是 `embed-amd64`，3.11.9+ 是 `embeddable-amd64`）；Python 2.7.18 是 `python2.2.7.18.nupkg`。

镜像分配（所有收录源均已用 WSL 下载并逐字节核对 SHA-256 与大小）：

- 3.15.3：`official` + `tuna` + `huaweicloud` + `bfsu` + `nju`
- 3.14.11 / 3.13.17：`official` + `ustc` + `tuna` + `huaweicloud` + `bfsu` + `nju`
- 3.12.10 / 3.11.9：`official` + `ustc` + `tuna` + `bfsu` + `nju`（华为云字节不一致，不含华为云）
- 3.10.11：`official` + `ustc` + `tuna` + `huaweicloud` + `bfsu` + `nju` + `aliyun`
- 3.5.4–3.9.13（legacy）：`official` + `tuna` + `huaweicloud` + `bfsu` + `nju` + `aliyun`
- 2.7.18：`nuget` + `nuget-cn`（Python 2 无官方 embeddable zip，也没有对应的 python.org 镜像文件）

> 注意：npmmirror 的 Python zip 与官方**字节不一致**（重新打包，大小相差几十字节），未收录。镜像必须与官方文件逐字节一致才能进入 manifest。

### 4.2 压缩包布局

- NuGet `.nupkg` 本质是 zip，Python 位于 `tools/`，`stripPrefix: "tools/"`；解压时忽略 `tools/` 之外的包元数据（`_rels/`、`package/`、`*.nuspec`、`[Content_Types].xml`、`.signature.p7s`），其余条目仍严格要求匹配 `stripPrefix`；
- python-build-standalone `install_only` 包通常有顶层 `python/`，`stripPrefix: "python/"`；
- embeddable zip 文件直接位于根目录，不含包管理器；pip/venv 由用户负责。

实际布局以 M0 验证为准，manifest 的 `stripPrefix` 必须与之匹配。

### 4.3 安装后配置

1. 确认 `python.exe` 可运行；
2. 不检测、不安装 pip/venv；发行包自带则按原样保留，不承诺可用；
3. 不修改用户全局 `PYTHONHOME` / `PYTHONPATH`；
4. 若检测到用户已设置 `PYTHONHOME`，给出警告（可能导致版本错乱），但不擅自删除。

### 4.4 shim

| shim | 目标 | 环境变量 |
|---|---|---|
| `python.exe` | `python.exe` | 无 |
| `python3.exe` | `python.exe` | 无（如平台/包支持） |

注意：不创建 `pip.exe`/`pip3.exe` 等包管理器 shim；用户需要使用 pip 时自行处理。Python 3 版本安装时按目录内 `python3.dll` 生成 `python` 与 `python3` 两条命令映射；Python 2.7.18 只有 `python` 映射，active 为 Python 2 时 `python3.exe` shim 提示当前版本不提供该命令。

### 4.5 验证

```text
python -V
```

预期：版本正确。pip/venv、ssl/sqlite3 等由发行版和用户自行负责，不纳入 DevHub 验证。

### 4.6 已知坑

- Windows 自带“应用执行别名” `python.exe`（位于 `%LOCALAPPDATA%\Microsoft\WindowsApps`），PATH 顺序会导致运行到 Store 安装器；
- `py.exe` 启动器可能绕过 DevHub 的 active 版本；
- `python3.exe` 并非所有发行方式都有；
- 用户全局 `PYTHONHOME` / `PYTHONPATH` 会干扰；
- 安装路径过长可能触发路径限制；
- 部分安全软件会拦截新出现的 `python.exe`。
- Python 2.7.18（官方 NuGet 包）需要 VC++ 2008 x64 运行库（`MSVCR90.dll`）；缺失时 smoke check 失败并给出安装提示，DevHub 不自动安装运行库。
- embeddable 包的 `python310._pth` 默认禁用 `site`，所以 Python 3.10.11 的交互式 REPL 中 `exit`/`quit` 不可用；用 `Ctrl+Z` + 回车，或 `import sys; sys.exit()` 退出。Python 3.13 的新 REPL 直接支持 `help`/`exit`/`quit` 命令，不同版本行为不完全一致。

### 4.7 Legacy Python 3.5–3.10 与 Python 2.7.18

- manifest 的 Python 3 stable：3.15.3 / 3.14.11 / 3.13.17 / 3.12.10 / 3.11.9；3.11.9 / 3.12.10 / 3.13.17 是各系列最后一个带 Windows 二进制的版本，3.14.11 / 3.15.3 为当前稳定 Windows embeddable 版本；3.16.0 为预发布，默认不收录。
- legacy Python 3：3.10.11 / 3.9.13 / 3.8.10 / 3.7.9 / 3.6.8 / 3.5.4，均为对应系列最后一个提供 Windows embeddable zip 的版本（`embed-amd64`），标记 `channel: legacy`。
- Python 2.7.18：官方 python.org 不提供 embeddable zip，使用 PSF 官方 NuGet 包 `python2` 2.7.18（`python2.2.7.18.nupkg`，11,528,291 bytes，SHA-256 `c8df5bd4c103f37a946e94f942a5625cdd84665ee160bbcc57af93857c892e22`，`stripPrefix: tools/`），标记 `channel: legacy`；需要 VC++ 2008 x64 运行库。
- 3.10.11 官方文件 `python-3.10.11-embed-amd64.zip`，8,629,277 bytes；新增 legacy 3.5–3.9 与 3.15.3 文件大小与 SHA-256 已从 TUNA 镜像下载核对，并与官方 `Content-Length` 比对一致。
- embeddable 包不包含 pip/venv；`_pth` 中被注释的只有 `#import site` 一行，`site.pyc` 本身存在，只是默认不自动导入。`exit`/`quit`/`help` 等由 `site` 提供，所以默认不可用。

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
| `GOTOOLCHAIN` | 不修改；由用户控制，DevHub 不管理自动下载工具链 |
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

预期：版本包含 `go1.<对应版本> windows/amd64`，`GOROOT` 等于 DevHub 的版本目录。

### 5.7 已知坑

- 用户全局 `GOROOT` 指向旧版本会导致混乱；shim 必须覆盖；
- `GOTOOLCHAIN=auto` 可能触发工具链自动下载；这是用户的选择，DevHub 不修改、不管理；
- 卸载后模块缓存（`GOPATH\pkg\mod`）仍存在，这是预期行为，不随运行时卸载删除；
- `go env -w` 写入用户级配置文件，DevHub 不主动修改。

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

| 来源 ID | 地址模式 | 状态（2026-12-15 抽查） |
|---|---|---|
| `official` | `https://github.com/adoptium/temurin{feature}-binaries/releases/download/{release-tag}/` | 可用，支持 Range |
| `proxy` | `https://gh-proxy.com/https://github.com/adoptium/temurin{feature}-binaries/releases/download/{release-tag}/` | 26 / 27 与 8u502 / 8u492 / 8u482 实测可下载；SHA-256 与官方一致 |
| `tuna` | `https://mirrors.tuna.tsinghua.edu.cn/Adoptium/{feature}/jdk/x64/windows/` | 仅保留各 feature 最新版本；8/11/17/21/25 可用，26/27 无目录 |
| `ustc` | `https://mirrors.ustc.edu.cn/adoptium/releases/temurin{feature}-binaries/{release-tag}/` | 8 / 11 / 25 最新版可用；17 / 21 目录停留在 17.0.9 / 21.0.9 |

`release-tag` 以 manifest 为准，例如 `jdk-27.0.1.1+4`、`jdk-25.0.5.1+2`、`jdk-11.0.33.1+1`、`jdk8u514-b01`。

- 8u514、11、25：`official` + `tuna` + `ustc`
- 17、21：`official` + `tuna`
- 8u512、8u504：仅 `official`；镜像站只保留 8u514 最新版
- 26、27、8u502、8u492、8u482：`proxy`（gh-proxy，priority 10）+ `official`（priority 20）；镜像站未收录，代理仅作传输通道，校验值仍取官方发布物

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
| `JAVA_HOME` | 激活时写入用户级变量，指向 JDK **根目录**；首次接管前把原值（含“原本未设置”）记录到 `state.json` 的 `javaHome`；停用/卸载时仅当当前值仍指向被移除的 DevHub JDK，才恢复备份或删除 |
| `PATH` | 不添加 JDK `bin`；`java`、`javac` 等命令通过 `<install_root>\bin` 的 shim 调用 |
| shim 启动环境 | 每次转发都显式设置 `JAVA_HOME=<版本根目录>`，避免用户会话中的旧值干扰 |
| `JDK_JAVA_OPTIONS` / `CLASSPATH` | 不修改，由用户控制 |
| Maven/Gradle | 不安装、不管理 |

若用户在本程序之外修改了 `JAVA_HOME`，后续停用/卸载不会强行覆盖，界面与 CLI 提示“未改动（已被外部修改）”。

### 6.5 shim

| shim | 目标 | 环境变量 |
|---|---|---|
| `java.exe`、`javac.exe`、`jar.exe`、`javadoc.exe`、`javap.exe`、`jshell.exe`、`jlink.exe`、`jmod.exe`、`keytool.exe`、`jdeps.exe`、`jcmd.exe`、`jconsole.exe`、`jdb.exe`、`jfr.exe`、`jmap.exe`、`jps.exe`、`jstack.exe`、`jstat.exe`、`jarsigner.exe`、`rmiregistry.exe`、`serialver.exe` | 对应版本目录下的 `bin\<命令>.exe` | `JAVA_HOME=<版本目录>` |

- 共 21 个 shim；shim 优先硬链接 `devhub.exe`，避免复制约 20 份。硬链接失败时回退为复制。
- 安装时按 `bin` 目录实际存在的文件生成该版本的 `commands`。JDK 8 只有 18 个命令，缺少 `jshell`、`jlink`、`jmod`；这些 shim 仍统一存在，但运行时会提示“当前版本不提供该命令”，不再报文件不存在。
- `javaw.exe` 需要 GUI-subsystem shim，首期不生成；需要时直接使用完整路径。
- 不创建 `mvn`、`gradle` 等生态工具 shim。

### 6.6 验证

```text
java -version
javac -version
```

`java -version` 输出到 stderr，属于正常行为；预期版本包含所选版本号（例如 `17.0.21.1` 或 `1.8.0_514`），`JAVA_HOME` 等于 DevHub 的版本目录。安装时的 smoke check 只验证运行时本体，不验证 Maven/Gradle。

### 6.7 已知坑

- 用户级 `JAVA_HOME` 是全局变量，会直接影响 IDE、构建工具和脚本；接管前必须备份并记录；CLI 提示，UI 不额外提示。
- 用户可能在 DevHub 外部再次修改 `JAVA_HOME`；卸载时不能无条件恢复旧备份，否则会覆盖用户的新配置。
- 系统级 `JAVA_HOME` 不由 DevHub 接管；若系统级值覆盖用户级值，需要用户自行处理。
- Java 进程可能长期占用 `bin\java.exe`，卸载时按文件占用流程提示关闭终端/IDE。
- 首期支持 JDK 8u514 / 8u512 / 8u504 / 8u502 / 8u492 / 8u482、11 / 17 / 21 / 25 LTS、26 / 27 (Temurin x64)；其他 vendor 与更早的 EOL 旧非 LTS 不在范围内。
- JDK 8 的命令集与 11+ 不同：没有 `jshell`、`jlink`、`jmod`；版本号使用 `8u514-b01` 形式，需要单独的排序规则。

## 7. Nginx

**MVP 决策**：使用 nginx.org 官方 Windows zip，收录 1.31.11（mainline）、1.30.9（stable）与 1.28.3–1.0.15 的 15 个最终 patch（legacy），共 17 个版本。运行时 adapter 只管理文件，不启动、停止或重载服务；站点配置（阶段 A）通过 `devhub-core::sites` 仅修改 `conf/nginx.conf` 的受控 include 标记块，不修改其它 Nginx 配置；阶段 B 运行层由 `devhub-core::site_runtime` 管理全局单 Nginx 实例与每站点 php-cgi（Job Object 生命周期、全局版本切换事务）。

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
| 启停 | 不管理；无参数运行会启动服务，由用户自行负责 |

### 7.5 验证

```text
nginx -v
```

输出到 stderr，退出码 0；预期包含安装的版本。`nginx -t` 可校验配置，但首期 smoke check 只用 `-v`。

### 7.6 已知坑

- 官方将 Windows 版标注为测试用途，性能与稳定性以官方说明为准；本程序只负责文件安装。
- 17 个版本的 `nginx.exe` 均只依赖系统 DLL（`KERNEL32` / `USER32` / `ADVAPI32` / `WS2_32` / `CRYPT32`，1.14.2 及更早另含 `GDI32`），不依赖 VC++ 运行库。
- 无参数运行会启动服务并占用端口；删除正在运行的版本时走通用文件占用流程，提示关闭进程后重试。
- 站点配置只修改 `conf/nginx.conf` 的受控 include 标记块；其它端口、日志路径仍由用户自行配置；不启停 Nginx 进程。

## 8. MariaDB

**MVP 决策**：使用 `archive.mariadb.org` 官方 Windows zip，收录 12.3.4（stable）与 11.8.10 / 11.4.14 / 10.11.20 / 10.6.28（LTS），共 5 个版本。只管理运行时文件，不初始化数据目录，不注册或启停服务。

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

包内自带 VC++ 2015-2022 运行库，解压后无需系统预装。

### 8.4 环境变量与 shim

| 项 | 处理 |
|---|---|
| 环境变量 | 不注入；shim 仅转发进程和退出码 |
| shim | 创建 `mariadb.exe`、`mysql.exe`、`mysqldump.exe`、`mysqladmin.exe`（客户端）。VM 实测 `bin` 内四个 exe 均存在（12.3.4 包内 51 个 exe） |
| 冲突 | `mysql`/`mysqldump`/`mysqladmin` 与 MySQL 运行时同名，归属见「跨运行时事项 → 共享命令名」 |
| 服务端 | `mariadbd.exe`、`mysqld.exe` 不创建 shim，避免误启动服务 |
| 数据目录 | 不运行 `mariadb-install-db`，不生成 `data\` |

### 8.5 验证

```text
mariadb --version
```

输出到 stdout，退出码 0；预期包含安装的版本。

### 8.6 已知坑

- 依赖 VC++ 2015-2022（`VCRUNTIME140` / `VCRUNTIME140_1`），但包内已自带，缺失系统运行库时仍可启动。
- 不初始化数据目录，`mariadbd` 无法直接启动；需要时由用户自行执行 `mariadb-install-db`。
- 12.3.4 为 stable 线，10.6 / 10.11 / 11.4 / 11.8 为 LTS；10.6 已接近 EOL，仅建议兼容场景使用。
- 卸载时若 `mysqld` 正在运行，目录占用走通用流程，提示关闭进程后重试。

## 9. PostgreSQL

**MVP 决策**：使用 EDB 官方 Windows binaries zip，收录 17.10 / 17.9 / 17.8 / 16.11 / 15.15，共 5 个版本。只管理运行时文件，不运行 `initdb`，不注册或启停服务。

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
| 数据目录 | 不运行 `initdb`，不生成 `data\` |

### 9.5 验证

```text
psql --version
```

输出到 stdout，退出码 0；预期包含安装的版本。

### 9.6 已知坑

- 依赖 VC++ 2015-2022 x64（`VCRUNTIME140`），包内不自带；缺失时 smoke check 失败并回滚，提示文案会说明需要安装运行库。
- 不初始化数据目录，`postgres` 无法直接启动；需要时由用户自行执行 `initdb`。
- 单源 EDB，包约 320 MB，国内下载可能较慢；下载中断会续传，但不会自动换源。
- 15.x 的支持窗口临近结束，仅建议兼容场景使用。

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

`node`、`npm`、`npx` 三个命令都使用 `devhub.exe` 物理副本作为 shim，**不生成 `.cmd`**。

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
- 若系统已安装 Node，`C:\Program Files\nodejs\npm.cmd` 若排在 DevHub `bin` 之前，cmd 下可能先命中旧命令；需保证 DevHub `bin` 在用户 PATH 前部。
- PowerShell 执行 `npm` 时按 `PATHEXT` 命中 `npm.exe`，不会执行发行包里的 `npm.ps1`；如需 ps1 行为，直接调用版本目录内的脚本。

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

因此不修改任何环境变量，只做 shim 转发即可。这些变量仅在用户项目有额外头文件/库目录时按需设置，不属于 DevHub 职责。

### 11.4 运行时 DLL 投放

llvm-mingw 把 C++、pthread、OpenMP、sanitizer 运行时都以 DLL 形式放在 `bin` 下。用户编译的 exe 运行时需要它们，而 Windows 只搜索「exe 所在目录 → System32 → PATH」。因此激活版本时把运行时 DLL 投放进 `DevHub\bin`（已在用户 PATH 最前），编译产物无需任何 PATH 手动配置即可运行。

| 项 | 规则 |
|---|---|
| 投放时机 | `devhub use llvm-mingw <ver>` 成功后；安装本身不投放（未激活不污染 `bin`） |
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
- 编译产物默认动态链接 libc++/libunwind。本机运行靠 `DevHub\bin` 的 DLL 投放解决；拷到其他机器需 `clang++ -static`。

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

- PHP、MySQL 5.x 等依赖 Visual C++ 运行库；设置页做**只读检测**（System32 哨兵 DLL 优先、注册表为辅），缺失项提供官方下载页链接，DevHub 不安装。
- 运行时仍可能因缺 DLL 启动失败，此时按 smoke check 失败处理，展示运行时自身错误和日志位置，不静默安装。

### 12.4 文件占用

- 卸载前尝试重命名版本目录，失败视为占用；
- 提示用户关闭终端、IDE、后台进程后重试；
- 不强制删除正在使用的文件。

### 12.5 启用与停用

安装与启用分离：安装后为「已安装未激活」，显式启用后才写入 `state.active`。

**停用**（`devhub unuse <runtime>` 或 UI 点击已启用的对勾）：

- 从 `state.active` 移除该运行时条目，不动任何已安装版本；
- **shim 保留**：之后执行 `php -v` 会提示「is installed but not active. Run `devhub use php <version>`」，比 `command not found` 更有指引性，也避免重建 shim；
- llvm-mingw 停用时**清除 `DevHub\bin` 中投放的运行时 DLL**——那批 DLL 属于 active 版本，停用后没有归属；
- 再次启用同一版本即恢复。

### 12.6 卸载

- 非活动版本直接删除；
- 活动版本必须选择替代版本，或确认“卸载并停用该运行时”；停用时清空 active，不自动挑选其他版本；
- 同运行时仍有其他已安装版本时保留 shim；最后一个版本卸载后移除 shim；
- **共享命令名的 shim 在卸载时保留**：若另一提供者（如从 MariaDB 卸载时看 MySQL）仍已安装，`mysql` / `mysqldump` / `mysqladmin` 三个 shim 不删除，避免对方命令消失；
- Java 卸载时，若 `JAVA_HOME` 仍指向被卸载的 JDK，恢复首次接管前的备份值或删除；最后一个 Java 版本卸载后清理备份记录；
- 删除版本目录；
- 清理安装记录与 active 状态；
- 不删除用户数据（如 Go 模块缓存、用户自行安装的 Python 包、项目文件）；
- 不自动删除下载缓存，由用户显式清理。

### 12.7 包管理器与生态工具

- DevHub **只提供运行时本体**；
- 不安装、升级、检测或生成 shim：pip/venv、Composer、npm、GOPROXY、GOTOOLCHAIN、Maven、Gradle 等；
- 运行时发行包自带这些工具时，按原样保留，不承诺其可用性；
- 包管理器、虚拟环境、第三方库和模块代理由用户自行负责。

### 12.8 多源下载策略

每个 artifact 可以带多个 `sources`，同一文件在所有源上内容一致，最终以 manifest 的 SHA-256 为准。

安装时的顺序：

1. 缓存命中且大小、SHA-256 通过 → 直接使用，不联网；
2. 有多个源时，并行发 `Range: bytes=0-524287` 探测（最多 4 秒，读到 512 KB 或 1.5 秒即停），按实测吞吐排序；
3. 选中源下载到 `cache/downloads/<file>.part`；
4. 下载失败或中断 → 保留 `.part`，按排名换下一个源，用 `Range` 从已有字节续传；
5. 服务器忽略 Range（返回 200）时清空 `.part` 重新下载；
6. 全部源失败或 SHA-256 不匹配 → 删除 `.part` 并报错，不产生半安装状态。

已知限制：

- 探测结果只代表当前连接的前几百 KB，不代表整包稳定速度；
- 阿里云镜像对空 `User-Agent` 返回 403（`denied by UA ACL`），HTTP 客户端统一发送 `devhub/<version>`；
- 华为云和 npmmirror 的 Python zip 与官方字节不一致，校验会失败，因此只收录 USTC 和清华镜像；
- `go.dev` 对 Range 的支持不稳定，实现会退回整包下载；
- 不做并发分片下载，也不自动记忆历史测速结果。

## 13. 来源矩阵（M0 填写）

> 本文中标注“实测/抽查”的结果仅代表 2026-12-11 当前开发机网络的一次抽样，不代表普遍情况；M0 必须在目标环境复测。

M0 必须对每个运行时、每个候选来源记录以下信息：

| 字段 | 说明 |
|---|---|
| runtime / version / variant | 测试对象 |
| 来源 ID / URL | 官方或镜像 |
| HTTP 状态 | 200/302/404/超时 |
| 连接耗时 / 下载速度 | 粗略记录即可 |
| 文件大小 | 与 manifest 比对 |
| SHA-256 | 实际计算值 |
| 解压结果 | 目录结构、是否完整 |
| 运行验证 | `php -v` / `python -V` / `go version` |
| 结论 | 可用 / 不稳定 / 不可用 |
| 备注 | 是否需要代理、是否被安全软件拦截 |

结果记录到 [notes/m0-findings.md](../notes/m0-findings.md)。

## 14. 各运行时完成定义（DoD）

### PHP

- [ ] 至少一个 NTS x64 版本可下载、校验、解压；
- [ ] `php.exe` 可运行，`php -v` 版本正确；
- [ ] `php.ini` 生成正确，扩展目录可用；
- [ ] shim 切换后 `php -v` 随 active 变化；
- [ ] 未激活时 shim 返回 `NotActive`；
- [ ] 卸载后目录与记录清理干净；同运行时仍有版本时保留 shim，最后版本移除；
- [ ] 来源不可用时有明确提示。

### Python

- [ ] D-03 已锁定发行方式（3.x embeddable + 2.7.18 NuGet）；
- [ ] Python 3.5.4 / 3.6.8 / 3.7.9 / 3.8.10 / 3.9.13 / 3.10.11 / 3.11.9 / 3.12.10 / 3.13.17 / 3.14.11 / 3.15.3 与 Python 2.7.18 全部可下载、校验、解压；
- [ ] `python -V` 正确，目录布局可用；Python 2.7.18 缺少 MSVCR90.dll 时给出 VC++ 2008 x64 运行库提示；
- [ ] 不验证、不管理 pip/venv；发行包自带工具按原样保留；
- [ ] Store 别名与 PATH 顺序有检测/提示；
- [ ] Python 3 激活时 `python3.exe` 可用；Python 2.7.18 激活时 `python3.exe` 提示不提供该命令；
- [ ] shim 切换正确；未激活时返回 `NotActive`；卸载干净。

### Go

- [ ] 官方/镜像至少两个来源可用；Go 1.27.5 / 1.26.12 / 1.25.14 / 1.25.9 / 1.24.13 / 1.23.12 / 1.22.12 / 1.21.13 / 1.20.14 均可下载校验，阿里云与南京大学镜像可用；
- [ ] `go version` 正确，`GOROOT` 指向版本目录；
- [ ] `gofmt` 可用；
- [ ] shim 切换正确；未激活时返回 `NotActive`；卸载干净；
- [ ] 不修改 `GOTOOLCHAIN`，由用户控制。

### Java

- [ ] Temurin JDK 27.0.1.1+4 / 26.0.2.1+1 / 11.0.33.1+1 / 17.0.21.1+2 / 21.0.13.1+2 / 25.0.5.1+2 / 8u514-b01 / 8u512-b09 / 8u504-b01 / 8u502-b07 / 8u492-b09 / 8u482-b08 x64 可下载、校验、解压；
- [ ] `java -version` 与 `javac -version` 均正确；
- [ ] 启用后用户级 `JAVA_HOME` 指向 JDK 根目录，原值已备份并记录；CLI 提示、UI 不额外提示；
- [ ] 停用/卸载时按条件恢复或删除 `JAVA_HOME`；外部修改不被覆盖；
- [ ] 21 个 Java shim 创建成功；未激活时返回 `NotActive`；卸载干净；
- [ ] JDK 8 的 `commands` 只包含实际存在的 18 个命令；`jshell` / `jlink` / `jmod` 给出明确“不支持”提示；
- [ ] 不把 JDK `bin` 加入 PATH，不创建 Maven/Gradle shim。

### Nginx

- [x] 官方 zip 17 个版本可下载、校验、解压；
- [x] `nginx -v` 输出正确，退出码 0；
- [x] shim 切换后 `bin\nginx.exe -v` 随 active 变化；未激活时返回 `NotActive`；
- [x] 卸载后目录与记录清理干净；最后一个版本卸载后移除 shim；
- [x] 官方源失败时回退到华为云；校验失败不落盘；
- [x] 运行时 adapter 不启动/停止服务，不修改 `conf/nginx.conf`；站点配置由 `devhub-core::sites` 单独管理受控 include 标记块；站点运行层由 `devhub-core::site_runtime` 管理 Nginx/php-cgi 进程。

### MariaDB

- [x] 官方 zip 5 个版本可下载、校验、解压；
- [x] `mariadb --version` 输出正确，退出码 0；
- [x] shim 切换后 `bin\mariadb.exe --version` 随 active 变化；`mysql` 同时创建；
- [x] 服务端 `mariadbd`/`mysqld` 不创建 shim；
- [x] 卸载后目录与记录清理干净；最后一个版本卸载后移除两个 shim；
- [x] 不初始化数据目录、不注册或启停服务；
- [ ] 新增的 12.3.4 / 11.4.14 / 10.11.20 / 10.6.28 待 VM 复测。

### PostgreSQL

- [x] 官方 zip 5 个版本可下载、校验、解压；
- [x] `psql --version` 输出正确，退出码 0；
- [x] shim 切换后 `bin\psql.exe --version` 随 active 变化；`pg_dump` 同时创建；
- [x] 服务端 `postgres`/`pg_ctl`/`initdb` 不创建 shim；
- [x] 卸载后目录与记录清理干净；最后一个版本卸载后移除两个 shim；
- [x] 不 initdb、不注册或启停服务；
- [ ] 新增的 17.9 / 17.8 / 16.11 / 15.15 待 VM 复测。

### Node.js

- [x] 官方 zip 3 个 LTS（26.15.0 / 24.24.0 / 22.24.0）可下载、校验（官方 SHASUMS 与清华镜像一致）、解压；
- [x] `node --version` 输出正确，退出码 0；
- [ ] legacy 20.20.2 / 18.20.8 / 16.20.2 / 14.21.3 可下载、校验、解压与 `node --version`（已补充，VM 待验证）；
- [x] 官方/TUNA/腾讯云/南京大学/npmmirror 已下载比对全部 7 个版本，逐字节一致（华为云 26.15.0 与 legacy 一致，24.24.0 / 22.24.0 无文件）；
- [x] 多版本切换后 `node -v` / `npm -v` / `npx -v` 均跟随 active 变化；
- [x] shim 为 `node.exe`/`npm.exe`/`npx.exe` 三个 devhub 副本，不产生 `.cmd`；
- [x] 卸载后目录、记录与三个 shim 均清理；
- [x] 不 shim `corepack`，不修改 npm registry 配置；
- [ ] `npm i -g` 全局包的落点与卸载连带删除待 VM 确认。

## 15. 待确认

- D-03 Python 发行方式（只验证 `python.exe` 与布局）；
- D-04 PHP 国内镜像与首期是否保留；
- 是否首期提供 `php-cgi.exe` 等运行时附加 shim。

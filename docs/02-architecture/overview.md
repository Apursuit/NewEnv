# 架构总览

> 状态：草案（待评审）｜最后更新：2026-12-16｜适用阶段：首期（Phase 1）

## 1. 设计原则

1. **核心与 UI 分离**：`devhub-core` 不依赖 GPUI，CLI 与桌面 UI 共用同一套命令和事件。
2. **manifest 驱动**：版本、变体、下载地址、校验值来自 manifest；UI 不实时抓取官网。
3. **适配器隔离运行时差异**：PHP/Python/Go/Java 的安装语义不同，由各自 adapter 处理，主流程保持稳定。
4. **绿色、无管理员权限**：所有写操作限制在用户目录；不写注册表（PATH 除外，且只写用户 PATH）。
5. **可恢复**：下载可续传，安装先落临时目录再原子提交，卸载失败不破坏状态。
6. **可审计**：安装记录保留来源、校验值和时间；每次操作有日志。
7. **安装与激活分离**：安装只产生“已安装未激活”，只有显式 `use` 才改变 active；未激活时 shim 给出明确错误。
8. **只提供运行时本体**：不接管 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN 等包管理器或生态工具。

## 2. 目标工作区

```text
DevHub/
├── Cargo.toml                 # workspace
├── crates/
│   ├── devhub-core/           # 领域逻辑，无 UI 依赖
│   ├── devhub-cli/            # 无界面验证工具
│   ├── devhub-shim/           # 运行时转发程序
│   └── devhub-app/            # GPUI 桌面应用
├── assets/
│   └── manifests/
│       └── manifest.json      # 首期内置基线 manifest
├── docs/
└── ...
```

当前仓库还是单 crate 的 hello world；上述结构是 M1 的目标形态，本次文档任务不改代码。详细目录、crate 边界与迁移步骤见 [project-structure.md](project-structure.md)。

### 2.1 各 crate 职责

| crate | 职责 | 不做什么 |
|---|---|---|
| `devhub-core` | manifest、来源选择、下载、校验、解压、安装/卸载、状态、shim 注册、PATH、日志、错误模型、Nginx 站点配置 | 不依赖 GPUI，不直接渲染；不管理 pip/venv、Composer 等包管理器 |
| `devhub-cli` | 调用 core，完成 init/config/list/install/use/uninstall/doctor；用于无 UI 验收 | 不复制业务逻辑 |
| `devhub-shim` | 按自身文件名解析 active 版本，注入运行时环境变量，转发进程和退出码 | 不承担安装逻辑 |
| `devhub-app` | GPUI 界面、交互状态、订阅 core 事件；可使用系统目录选择器、打开目录/日志等平台 UI 能力 | 不做业务文件 IO、网络、PATH 修改或状态读写 |

## 3. core 内部模块

```text
devhub-core
├── catalog        # manifest 加载、校验、查询、版本排序
├── config         # bootstrap、安装根目录初始化、PATH 选项
├── source         # 来源探测、排序与回退决策
├── download       # HTTP、Range 续传、进度、缓存
├── verify         # SHA-256、大小校验
├── archive        # zip/tar.gz 解压、路径安全
├── adapter        # PHP/Python/Go/Java 的安装配方
├── install        # 安装编排、staging、原子提交、回滚
├── store          # 安装记录、state.json、激活状态
├── shim           # shim 注册、解析、环境变量
├── env            # 用户 PATH 读写、只移除 DevHub 条目、别名检测
├── job            # 任务队列、取消、事件
└── diag           # tracing、错误分类、日志路径
```

## 4. 数据模型

### 4.1 版本标识

版本不是单纯字符串，而是三元组：

```text
RuntimeKey = (runtime, version, variant)
例：
  php / 8.3.14 / nts-x64
  php / 8.3.14 / ts-x64
  python / 3.12.8 / nuget-x64
  go / 1.23.4 / amd64
```

原因：

- PHP 同一版本有 NTS/TS、x64/x86；
- Python 有不同发行方式和架构；
- Go 有 amd64/arm64；
- Java 同一版本只有 Temurin x64；JDK 8 缺少 `jshell` / `jlink` / `jmod`，按版本生成命令；

`variant` 必须在同一 `(runtime, version)` 下唯一。

### 4.2 核心对象

```text
Artifact {
  archive: zip | tar.gz
  strip_prefix: string
  size: u64
  sha256: hex
  sources: [ { id, url, priority, region? } ]
  post_install: [action_id]
}

Variant {
  id, arch, flavor, display_name, artifact
}

VersionEntry {
  version, channel, variants
}

InstalledRuntime {
  key: RuntimeKey
  path
  source_url
  sha256
  installed_at
  status: ok | broken
  commands: Map<command_name, relative_exe_path>
}

State {
  schema_version
  active: Map<RuntimeId, RuntimeKey>
  installed: Map<RuntimeKey, InstalledRuntime>
}
```

安装根目录由固定位置的 `bootstrap.json` 记录，不重复写进 `state.json`；`state.json` 只描述该根目录下的安装与激活状态。

### 4.3 状态模型

```text
未安装 → 已安装未激活 → 已激活 → 损坏
```

- 安装成功只进入“已安装未激活”，不改变 active；
- `use`/“启用此版本”写入 active，进入“已激活”；
- 只要运行时仍有已安装版本，对应 shim 就存在；未激活时 shim 返回 `NotActive` 错误；
- 该运行时没有已安装版本时，不创建对应 shim。

`state.json` 最小契约：

```json
{
  "schemaVersion": 1,
  "active": {
    "php": { "version": "8.3.14", "variant": "nts-x64" }
  },
  "installed": [
    {
      "runtime": "php",
      "version": "8.3.14",
      "variant": "nts-x64",
      "path": "D:\\DevHub\\versions\\php\\8.3.14-nts-x64",
      "sourceUrl": "https://...",
      "sha256": "...",
      "installedAt": "2026-12-11T00:00:00Z",
      "status": "ok",
      "commands": { "php": "php.exe" }
    }
  ]
}
```

- JSON 使用 camelCase，Rust 内部使用 snake_case 映射；
- `bootstrap.json` 是根目录的唯一指针，`state.json` 不重复保存 `installRoot`；
- `commands` 记录安装时的命令映射，shim 只读 state，不解析 manifest。

### 4.4 任务与事件

安装/卸载以任务（job）执行，core 向外发事件：

```text
JobStarted { id, kind, key }
PhaseChanged { id, phase }        // downloading / verifying / extracting / configuring / committing
DownloadProgress { id, downloaded, total, speed, source_id }
JobFinished { id, key }
JobFailed { id, key, error }
StateChanged { ... }
```

UI 和 CLI 都只消费这些事件；core 不关心展示方式。

## 5. 目录布局

安装根目录由用户首启或 `devhub init` 选择，默认 `%LOCALAPPDATA%\DevHub`（见 [ADR-0005](../adr/0005-per-user-install-root.md)）。应用用一个固定位置的指针文件记住选择。

默认情况（`install_root = %LOCALAPPDATA%\DevHub`）：

```text
%LOCALAPPDATA%\DevHub\
├── bootstrap.json                        # 固定指针，记录 install_root
├── bin\                                  # shim 目录，PATH 唯一注入点
│   ├── devhub.exe
│   ├── php.exe
│   ├── python.exe
│   ├── go.exe
│   └── ...
├── versions\
│   ├── php\
│   │   └── 8.3.14-nts-x64\
│   ├── python\
│   │   └── 3.12.8-nuget-x64\
│   ├── go\
│   │   └── 1.23.4-amd64\
│   └── nginx\
│       └── 1.31.11-windows-x64\
├── cache\
│   ├── downloads\                        # 压缩包缓存
│   └── tmp\                              # 解压临时目录
├── config\
│   ├── state.json                        # 安装记录 + 激活状态 + commands
│   ├── downloads.json                    # 下载管理 `.part` 派生快照（非权威）
│   ├── download-history.json             # 下载任务历史（峰值/来源/时间/用时）
│   ├── pending-partial-cleanup.txt       # 已删除任务待清理 `.part` 文件名（启动兜底）
│   ├── sites.json                        # Nginx 站点定义（阶段 A，schemaVersion 2）
│   ├── nginx\
│   │   ├── sites\<site-id>.conf          # 每个站点始终生成的配置
│   │   ├── enabled.conf                  # 已启用站点 include 清单
│   │   ├── runtime\                      # 阶段 B 运行层运行日志
│   │   └── backups\                      # nginx.conf 写前备份
│   └── .lock                             # 单实例安装锁
└── logs\
    ├── app.log                           # 应用日志
    ├── error.log                         # 错误日志
    └── sites\<site-id>\                  # 站点 access.log / error.log / php-cgi.log
```

用户选择其他目录时（例如 `D:\DevHub`）：

```text
%LOCALAPPDATA%\DevHub\
└── bootstrap.json                        # 只保留指针

D:\DevHub\
├── bin\
├── versions\
├── cache\
├── config\
└── logs\
```

约定：

- `bootstrap.json` 固定在 `%LOCALAPPDATA%\DevHub`，与用户选择的安装根目录解耦；
- app/CLI 先读 `bootstrap.json`，找不到或损坏时提示用户重新选择/定位；
- shim 从自身路径（`<install_root>\bin\php.exe`）推导安装根目录，不依赖 bootstrap；
- 版本目录名 = `version-variant`，保证同版本不同变体可共存；
- `cache/tmp` 与目标目录在同一卷，保证 rename 原子性；
- 所有路径使用绝对路径；对外展示时再缩短；
- 状态文件写入采用“临时文件 + rename”，避免半写；
- Nginx 站点配置（阶段 A）只写 `config/sites.json`、`config/nginx/` 与 `logs/sites/`；`conf/nginx.conf` 只改受控 include 标记块；阶段 B 运行层维护全局启用的单个 Nginx 实例，每站点 php-cgi 输出写入 `logs/sites/<id>/php-cgi.log`，进程由 Job Object 托管；Tomcat 运行层（阶段 A，VM 已验证通过）使用全局单 Tomcat 版本与 Job Object 托管，控制台日志写版本目录 `logs/devhub-console.log`，不修改 `server.xml`；
- 下载任务历史写 `config/download-history.json`；删除或清空任务时清理对应 `.part`，被占用时记录到 `config/pending-partial-cleanup.txt`，启动加载数据前兜底清理并过滤派生快照；
- 崩溃恢复时，以 `state.json` 为准并扫描 `versions/` 校正；
- 安装根目录必须是本地固定磁盘上的绝对路径，不能是盘符根、UNC/网络盘、可移动盘、光盘或未就绪盘符或受保护目录；
- 首期不支持安装后迁移根目录；更换根目录需要重新选择目录并重新安装（建议使用空目录）。

## 6. 安装流水线

```text
resolve → preflight → download → verify → extract(staging) → post-install
        → smoke check → atomic commit → record → shim ensure → done
```

### 6.1 各阶段要求

| 阶段 | 要求 | 失败处理 |
|---|---|---|
| resolve | 从 manifest 找到唯一 artifact；校验 schema | 报 manifest 错误，不开始下载 |
| preflight | 检查架构、磁盘空间、已安装状态、安装根目录可写 | 明确提示，不创建半成品 |
| download | 按来源优先级；支持 Range；写入 `.part` | 保留可续传部分；全部来源失败则报错 |
| verify | SHA-256 + 大小 | 删除坏文件；尝试下一来源 |
| extract | 解压到 `cache/tmp/<uuid>`；防 zip-slip | 清理临时目录；不触碰已有版本 |
| post-install | 执行 adapter 声明的内置动作（如生成 php.ini） | 回滚 staging；不提交 |
| smoke check | 运行运行时最小命令（如 `php -v`） | 标记失败；删除 staging |
| commit | 同卷 rename 到 `versions/<runtime>/<version>-<variant>` | 失败则保留 staging 供诊断 |
| record | 原子写 `state.json` | 失败则回滚目录或标记 broken |
| shim | 确保 shim 存在；不覆盖用户文件 | 记录警告，不阻断安装 |

> 流水线只产生“已安装未激活”状态，不写 active。激活由独立的 `use` 命令或界面操作完成。

### 6.2 取消与回滚

- 用户取消下载：停止请求，保留 `.part`（可续传）或按策略清理；
- 用户取消解压/配置：删除 staging，不影响已安装版本；
- 提交前任何失败：`state.json` 不变；
- 提交后记录失败：下次启动扫描目录，提示“发现未登记版本”，可修复或删除。

### 6.3 缓存策略

- 下载完成后压缩包保留在 `cache/downloads`，便于重装和离线恢复；
- 缓存按 SHA-256 命名，天然去重；
- 首期提供“清理缓存”，不自动按 LRU 删除；
- 卸载版本不自动删除缓存（避免影响重装），由用户显式清理。

## 7. 激活与 shim

### 7.1 激活

- `state.json` 中每个运行时保存一个 `active: RuntimeKey`；
- 安装不自动写 active；只有 `use`/“启用此版本”才启用；
- 激活只改配置，不移动文件、不改 PATH、不建软链接；
- 激活不存在的版本时拒绝，并提示先安装；
- 激活后提示保持简洁（“已启用 X Y”）；shim 每次调用读取最新 active，同一终端即时切换。

### 7.2 shim 机制

- `bin` 中每个命令是一个 `devhub-shim.exe` 的副本，通过自身文件名识别命令；
- 该运行时至少有一个已安装版本时才创建对应 shim；最后一个版本卸载后移除；
- shim 从自身 exe 路径推导安装根目录（`bin` 的父目录），读取 `<install_root>\config\state.json`；
- shim 解析出真实可执行文件路径；
- shim 设置运行时所需环境变量（如 Go 的 `GOROOT`、PHP 的 `PHPRC`、Java 的 `JAVA_HOME`），再以子进程启动真实程序；
- 透传 stdin/stdout/stderr 和退出码；
- 没有 active 时返回 `NotActive`，提示运行 `devhub use` 或在 DevHub 中选择版本；退出码非 0；
- 不创建 pip/venv、Composer、npm 等包管理器 shim；这些由用户负责。

> MVP 临时实现：`bin\php.exe` 是 `devhub.exe` 的副本，按自身文件名进入 shim 分支；正式版本再替换为独立的 `devhub-shim.exe`。

### 7.3 PATH

- 只把 `<install_root>\bin` 加入**用户** PATH；
- 是否加入由用户在首启或 `devhub init` 选择；可以选择“暂不加入”，安装和本地使用不受影响；
- 加入时前置到用户 PATH；移除时只删除 DevHub 添加的条目，不覆盖用户之后新增的其他条目；
- 修改后广播环境变量变更，新终端才能读取新值；
- 不静默修改，不在用户未确认时改动 PATH；
- 检测 Windows Store 的 `python.exe` 别名与 `py.exe`，并显示 `where.exe` 的实际解析顺序；
- 只改用户 PATH 无法覆盖系统 PATH 中的同名程序；发现系统级冲突时由 `doctor` 提示，不承诺 shim 必然优先；
- 不修改系统 PATH，不要求管理员权限。

## 8. 卸载流程

```text
选择版本 → 检查是否 active → 检查占用 → 移动到 trash → 删除 → 更新记录 → 事件
```

- 非活动版本可直接卸载；
- 活动版本必须先选择替代版本，或确认“卸载并停用该运行时”；停用时清空 active，不自动挑选其他版本；
- 同运行时仍有其他已安装版本时保留 shim；最后一个版本卸载后移除 shim；
- 检测占用：尝试重命名版本目录；失败则提示关闭相关程序；
- 删除策略：先 rename 到 `cache/tmp/trash-<uuid>`，再异步删除；失败则下次启动清理；
- 记录更新失败时，保留目录并标记 broken，避免“记录没了文件还在”。

## 9. 并发、锁与恢复

- **单实例安装锁**：`config/.lock` 防止两个 DevHub 同时安装/卸载；
- **任务串行**：首期同一时间只执行一个安装/卸载任务，避免状态竞争；
- **状态读写**：读多写少；写操作加锁并原子替换；
- **崩溃恢复**：启动时校验 `state.json`；损坏则备份并尝试从目录扫描重建；
- **shim 读取**：shim 只读状态，不加安装锁；状态损坏时给出明确错误，不静默猜测。

## 10. UI 与 core 的边界

- core 提供异步命令接口和事件流，不包含 GPUI 类型；
- UI 在后台运行时（Tokio）执行命令，渲染线程只处理状态更新；
- UI 不做业务文件 IO、发 HTTP、解压、改 PATH 或读写 state；允许使用系统目录选择器、打开目录/日志、剪贴板等平台 UI 能力；
- CLI 与 UI 调用同一套接口，保证行为一致；
- 事件包含足够的用户可见信息（阶段、进度、来源、错误分类），UI 不做业务推断。

## 11. 错误模型

错误分为可重试与不可重试，并带用户提示：

| 分类 | 示例 | 可重试 |
|---|---|---|
| Network | 连接失败、DNS、代理错误 | 是 |
| Timeout | 连接/读取超时 | 是 |
| HttpStatus | 404、403、5xx | 视状态码 |
| ChecksumMismatch | SHA-256 不符 | 是（换源） |
| SizeMismatch | 大小不符 | 是（换源） |
| DiskFull | 磁盘空间不足 | 否（清理后重试） |
| PermissionDenied | 目录不可写 | 否（改目录/权限） |
| FileLocked | 文件被占用 | 是（关闭程序后） |
| ArchiveInvalid | 压缩包损坏 | 是（换源） |
| PathUnsafe | zip-slip/非法路径 | 否 |
| UnsupportedArch | 架构不支持 | 否 |
| ManifestInvalid | 清单缺字段/校验值非法 | 否（更新应用/清单） |
| StateCorrupt | 状态文件损坏 | 视恢复结果 |
| NotActive | 运行时已安装但没有 active 版本 | 是（执行 use 后） |
| NotFound | 版本/变体不存在 | 否 |

错误对象至少包含：分类、用户可读消息、技术详情、是否可重试、相关来源/路径、日志位置。

## 12. 安全边界

- 只允许 HTTPS 下载（本地测试 fixture 除外）；
- SHA-256 与大小必校验；校验失败绝不安装；
- 解压拒绝绝对路径、`..`、盘符、符号链接和越界路径；
- 不执行下载包内的脚本；post-install 仅限代码中预定义的内置动作；
- 安装根目录不得位于 `Program Files`、`System32` 等受保护目录；不得是盘符根、UNC/网络盘或可移动盘；
- 安装根目录必须由用户明确选择，默认值 `%LOCALAPPDATA%\DevHub` 只是预填；
- 日志不记录敏感 token；下载 URL 如含签名参数需脱敏；
- manifest 本身是信任根；首期随应用分发，后续通过 HTTPS 更新并增加签名校验。

## 13. 决策与后续

- D-01 安装根目录：已确认由用户首启或 `devhub init` 选择，默认 `%LOCALAPPDATA%\DevHub`（ADR-0005）；
- D-02 PATH 接管：已确认由用户选择是否加入；加入时前置，移除时只删除 DevHub 条目（ADR-0003）；
- 状态模型：已确认“未安装 → 已安装未激活 → 已激活 → 损坏”，安装不自动激活；
- M1 初始化：已确认增加 `devhub init` 与 `devhub config`；
- `devhub.exe` 放在 `<install_root>\bin`，跳过 PATH 时使用完整路径；
- 首页“重新加载”只读取本地 manifest 和状态；
- 首期不检查 VC++ 运行库；
- D-03 Python 发行版：3.x 使用官方 embeddable 3.5.4–3.15.3（3.5–3.10 legacy，3.11–3.15 stable）；2.7.18 使用官方 PSF NuGet 包 `python2`（legacy，需 VC++ 2008 x64 运行库 MSVCR90.dll）；只保证 `python.exe` 与布局；pip/venv 用户负责；
- D-04 PHP 来源：官方可用，无 Windows 二进制镜像；接受官方源 + 断点续传；
- D-05 GPUI + GNU 兼容性：已通过；
- D-17 Java：Temurin JDK 8u514 / 8u512 / 8u504 / 8u502 / 8u492 / 8u482、11 / 17 / 21 / 25 LTS、27 / 26 x64；接管用户级 `JAVA_HOME`；
- D-16 包管理器边界：仅提供运行时本体，不管理 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN、Maven/Gradle；
- 状态文件首期使用 JSON；若后续并发/查询需求增加，再评估 SQLite；
- manifest 远程更新与签名属于后续版本；
- 项目级切换属于后续版本，预留 `DEVHUB_<RUNTIME>_VERSION` 环境变量覆盖机制，但首期不实现。

# 项目结构规划

> 状态：草案（待评审）｜最后更新：2026-12-16｜适用阶段：首期（Phase 1）
>
> 本文回答“代码准备怎么放”。当前仓库已建立 workspace；M1 已完成，M2 正在收尾（概览/环境/数据库/网站/下载管理/日志/设置/关于页均已实现，M2-04 删除与关于页 VM 已验证）。已实现 PHP/Python/Go/Java/Nginx/Tomcat/Caddy/MariaDB/PostgreSQL/SQLite/Node.js/MySQL/LLVM MinGW 运行时接入、下载多源选源/续传/峰值/历史与 `.part` 清理、统一来源注册表、Nginx 站点配置阶段 A、Nginx 站点运行层阶段 B 首版、Tomcat 运行层阶段 A（VM 已验证通过）、统一弹窗与页面 UI 打磨；Caddy 与数据库服务运行层待做，首启目录选择与来源顺序设置待做。`devhub-app` 使用 `gpui-kit =0.13.0`，业务能力集中在 core，`devhub-shim` 当前通过复制 `devhub.exe` 的临时方案提供 shim 入口。

## 1. 结论先行

首期采用 **Cargo workspace + 四个 crate**：

```text
devhub-core   领域逻辑：manifest、下载、校验、安装、状态、PATH、shim 规则
devhub-cli    无界面命令行，用于 M1 闭环验收和日常诊断
devhub-shim   统一转发程序，放到安装根目录的 bin 下
devhub-app    GPUI 桌面应用，只依赖 core 的公开接口
```

依赖方向只有一个：

```text
devhub-cli ─┐
devhub-app ─┼──> devhub-core
devhub-shim ┘
```

`devhub-core` **不依赖 GPUI**；`devhub-app` **不做业务文件 IO、网络和 PATH 修改**，但可以使用系统目录选择器、打开目录/日志、剪贴板等平台 UI 能力。这是 [ADR-0001](../adr/0001-core-ui-separation.md) 的落地方式。

## 2. 目标目录树

```text
DevHub/
├── Cargo.toml                       # [workspace]，只保留 workspace 配置
├── Cargo.lock                       # 提交，保证可复现
├── rust-toolchain.toml              # 固定 stable-x86_64-pc-windows-gnu
├── crates/
│   ├── devhub-core/
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── lib.rs               # 公开入口，重导出稳定 API
│   │   │   ├── error.rs             # 错误分类、用户提示、来源/阶段
│   │   │   ├── config.rs            # bootstrap、安装根目录校验
│   │   │   ├── catalog/             # manifest 加载、校验、查询、排序
│   │   │   │   ├── mod.rs
│   │   │   │   ├── schema.rs
│   │   │   │   └── query.rs
│   │   │   ├── source.rs            # 来源探测、排序与回退决策
│   │   │   ├── download.rs          # HTTP、Range、进度、缓存
│   │   │   ├── verify.rs            # SHA-256、大小校验
│   │   │   ├── archive.rs           # zip/tar.gz、zip-slip 防护
│   │   │   ├── install/             # 安装编排、staging、提交、回滚
│   │   │   │   ├── mod.rs
│   │   │   │   ├── pipeline.rs
│   │   │   │   └── post_install.rs
│   │   │   ├── adapter/             # PHP/Python/Go/Java 的差异
│   │   │   │   ├── mod.rs
│   │   │   │   ├── php.rs
│   │   │   │   ├── python.rs
│   │   │   │   └── go.rs
│   │   │   ├── store/               # state.json、安装记录、active
│   │   │   │   ├── mod.rs
│   │   │   │   ├── state.rs
│   │   │   │   └── bootstrap.rs
│   │   │   ├── env.rs               # 用户 PATH 读写、只移除 DevHub 条目、别名检测
│   │   │   ├── sites.rs             # Nginx 站点配置（阶段 A）：sites.json、enabled.conf、nginx -t 与回滚
│   │   │   ├── site_runtime.rs      # Nginx/php-cgi 运行层（阶段 B）：Job Object、运行配置、启停/重载、状态与回滚
│   │   │   ├── tomcat_runtime.rs    # Tomcat 运行层（阶段 A）：全局单版本、Java 兼容检查、只读端口检测、异步启停
│   │   │   ├── shim.rs              # shim 注册、文件名解析、环境变量
│   │   │   ├── job.rs               # 任务、取消、事件
│   │   │   └── diag.rs              # 日志、诊断信息
│   │   └── tests/                   # 集成测试
│   ├── devhub-cli/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       ├── cli.rs               # 参数定义
│   │       └── commands/
│   │           ├── mod.rs
│   │           ├── init.rs
│   │           ├── config.rs
│   │           ├── list.rs
│   │           ├── install.rs
│   │           ├── use_cmd.rs
│   │           ├── uninstall.rs
│   │           └── doctor.rs
│   ├── devhub-shim/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       └── main.rs              # 保持极薄，只做解析与转发
│   └── devhub-app/
│       ├── Cargo.toml
│       └── src/
│           ├── main.rs              # GPUI 入口（M2-01 已实现）
│           ├── app.rs               # 应用生命周期、全局状态（M2-01 已实现）
│           ├── theme.rs             # 主题与字体（后续）
│           ├── bridge.rs            # core 命令/事件 -> UI 状态（后续）
│           ├── views/
│           │   ├── mod.rs
│           │   ├── main_window.rs
│           │   ├── runtime_list.rs
│           │   ├── version_list.rs
│           │   ├── install_dialog.rs
│           │   ├── settings.rs
│           │   ├── first_run.rs
│           │   ├── about.rs         # M2-04 关于页（路径与环境）
│           │   └── runtimes.rs      # 运行时列表与操作
│           └── components/          # 项目内可复用小组件
├── assets/
│   └── manifests/
│       └── manifest.json            # 首期内置基线清单
├── tests/
│   └── fixtures/                    # 故障注入 fixture（不进发布包）
├── docs/
│   ├── reference/                   # 文档获取说明（实际资料在 .ref/，不提交）
│   └── ...
└── .ref/                            # 本地 GPUI/GPUI Kit 文档，git 忽略
```

说明：

- `devhub-app` 的 `views/` 只是建议拆分，M2 可按实际 UI 复杂度调整；
- `tests/fixtures/` 可以放本地 HTTP fixture、坏 zip、错误 manifest 等；
- `assets/manifests/manifest.json` 是运行时数据，不写死在 Rust 代码里；manifest 和 adapter 是 DevHub 内部实现，用户无需提供或编辑；
- `.ref/` 只用于本地查文档，见 [docs/reference/README.md](../reference/README.md)。

## 3. crate 职责与依赖

| crate | 依赖 | 职责 | 明确不做 |
|---|---|---|---|
| `devhub-core` | Tokio、Reqwest、Serde、zip 等 | manifest、来源、下载、校验、解压、安装、状态、PATH、shim 规则、错误与日志 | 不依赖 GPUI；不渲染；不读命令行参数；不管理 pip/venv、Composer 等包管理器 |
| `devhub-cli` | `devhub-core`、clap | 提供 `init/config/list/install/use/uninstall/doctor`，验证无 UI 闭环 | 不复制业务逻辑；不直接改 state/PATH |
| `devhub-shim` | 尽量少；优先只依赖 `devhub-core` 的状态/配置能力 | 按自身文件名解析 active 版本，注入环境变量，转发进程；未激活时返回明确错误 | 不做安装；不访问网络；不解析 manifest |
| `devhub-app` | `devhub-core`、`gpui-kit` | 窗口、视图、交互状态、订阅 core 事件；可使用系统目录选择器、打开目录/日志等平台 UI 能力 | 不做业务文件 IO、网络、PATH 修改或状态读写；不复制业务规则 |

### 3.1 shim 的体积边界

`devhub-shim` 需要快速启动，不能把下载、解压、HTTP 等重依赖带进来。首期有两种实现路径：

1. `devhub-core` 通过 feature 拆分出 `state`/`config` 轻量能力，shim 只启用这部分；
2. 如果 feature 方案导致依赖仍然过重，再拆一个很小的 `devhub-types`/`devhub-state` crate，专门放状态结构和路径解析。

首期优先方案 1，避免过早增加 crate。是否拆分由 M1 的 shim 体积/启动实测决定，不提前承诺。

> MVP 临时方案：安装 PHP 时把 `devhub.exe` 复制为 `<install_root>\bin\php.exe`，按文件名进入 shim 分支；这样只需要分发一个 exe。`devhub-shim` crate 仍是正式方向的瘦 shim，后续替换。

## 4. `devhub-core` 模块边界

| 模块 | 输入 | 输出 | 关键约束 |
|---|---|---|---|
| `catalog` | `manifest.json` | 版本、变体、artifact | 严格 schema 校验；未知字段/动作拒绝 |
| `source` | artifact 的 sources | 有序来源列表 | 只做决策，不发请求；可测试 |
| `config` | bootstrap、安装根目录校验 | 初始化结果、配置 | 首期根目录不可迁移 |
| `download` | URL、目标路径、进度回调 | 完整文件或 `.part` | 超时、Range、取消；不校验业务规则 |
| `verify` | 文件、期望大小/SHA-256 | 通过/失败 | 失败必须删除坏文件 |
| `archive` | 压缩包、staging 目录 | 解压后的目录 | 拒绝 zip-slip、绝对路径、盘符、符号链接 |
| `adapter` | 运行时类型、解压目录 | post-install 动作、可执行文件路径 | 只使用注册过的内置动作 |
| `install` | 计划、来源、状态 | 安装结果/事件 | staging + 原子提交；失败不碰已有版本 |
| `store` | 状态文件、bootstrap | 安装记录、active、根目录 | 原子写；损坏可恢复/提示 |
| `env` | 用户 PATH、安装根目录 | 新 PATH、PATH 状态 | 只改用户 PATH；前置加入；移除只删除 DevHub 条目；不静默 |
| `shim` | active 状态、命令名 | 真实 exe 路径、环境变量 | 解析失败给明确错误，不静默回退 |
| `job` | 命令 | 事件流、取消句柄 | 单任务串行；事件与 UI 无关 |
| `diag` | 错误、阶段、来源 | 用户提示、日志 | 不记录敏感 token |

## 5. 依赖规则

1. **core 不出现 GPUI 类型**：`cargo tree -p devhub-core` 中不应出现 `gpui`/`gpui-kit`。
2. **app 不做业务 IO**：文件、网络、PATH、进程启动和状态读写都通过 core 的命令接口；系统目录选择器、打开目录/日志、剪贴板等平台 UI 能力除外。
3. **CLI 不复制逻辑**：CLI 只做参数解析、调用 core、格式化输出。
4. **shim 不解析 manifest**：shim 只需要 active 版本和路径。
5. **adapter 不互相调用**：PHP/Python/Go/Java 共享主流水线，差异放在各自 adapter。
6. **UI 事件不携带平台类型**：core 事件只包含路径、阶段、进度、错误等可序列化信息。
7. **不把运行时数据写进代码**：版本、URL、SHA-256 属于 manifest，不属于 Rust 常量。
8. **不引入第二套状态**：`state.json` 是唯一安装/激活事实来源；UI 只持有投影。

## 6. 数据与配置位置

安装根目录由用户首启或 `devhub init` 选择（见 [ADR-0005](../adr/0005-per-user-install-root.md)），默认 `%LOCALAPPDATA%\DevHub`。

```text
%LOCALAPPDATA%\DevHub\
├── bootstrap.json                  # 固定指针，记录用户选择的 install_root
└── ...                             # 默认根目录内容；自定义根目录时这里只有 bootstrap.json

<install_root>\
├── bin\                            # shim + devhub.exe，PATH 唯一注入点
├── versions\                       # 运行时版本
├── cache\                          # 下载缓存、临时目录
├── config\
│   ├── state.json                  # 安装记录 + active + commands
│   └── .lock                       # 单实例锁
└── logs\
```

- `bootstrap.json` 固定在 `%LOCALAPPDATA%\DevHub`，与安装根目录解耦；
- `state.json` 记录安装记录、active 和 `commands` 映射；根目录不写进 state；
- `shim` 从自身路径（`<install_root>\bin\php.exe`）推导安装根目录，不依赖 bootstrap；
- `devhub.exe` 位于 `<install_root>\bin`；跳过 PATH 时使用完整路径；
- app/CLI 先读 bootstrap，找不到或损坏时提示用户选择/定位根目录；
- 根目录只接受本地固定磁盘上的绝对路径，不接受 UNC/网络盘/可移动盘/光盘/未就绪盘符/盘符根；
- 首期不支持安装后迁移根目录；设置页展示实际路径并提供“打开目录”。

## 7. 接口约定

core 对 UI/CLI 暴露一个窄接口，避免 UI 直接摸内部模块：

```text
Core
├── init(options) -> Result
├── config() -> Config
├── set_path(mode) -> Result
├── path_status() -> PathStatus
├── load_manifest()
├── list_available(runtime)
├── list_installed()
├── install(plan) -> JobHandle
├── use_version(key) -> Result
├── uninstall(key) -> Result
├── doctor() -> Report
└── subscribe() -> EventStream
```

约定：

- 命令是异步的；UI 不阻塞渲染线程；
- 长任务返回 `JobHandle`，支持 `cancel()`；
- 事件至少包含 `job_id`、阶段、进度、来源、错误分类；
- 错误对象包含用户可读消息、技术详情、是否可重试、日志路径；
- 不在 core 的公开 API 中暴露 `reqwest::Error`、`zip::Error` 等第三方类型，统一转换为 `DevHubError`。

## 8. 测试布局

| 测试 | 位置 |
|---|---|
| manifest schema/排序/来源决策 | `crates/devhub-core/src/**` 单元测试 |
| 下载/校验/解压/安装流水线 | `crates/devhub-core/tests/` + `tests/fixtures/` |
| 状态原子写/崩溃恢复 | `crates/devhub-core/tests/` |
| shim 解析/退出码/环境变量 | `crates/devhub-shim/tests/` 或 core 集成测试 |
| CLI 参数/输出/退出码 | `crates/devhub-cli/tests/` |
| UI 主流程/中文/DPI | `devhub-app` 手动测试，必要时 GPUI 测试 |
| 干净 VM 全流程 | 手动，发布前必做 |

详细用例见 [test-matrix.md](../04-quality/test-matrix.md)。

## 9. M1 迁移步骤

1. **M1-01**：把根 `Cargo.toml` 改为 workspace；建立四个 crate 的空骨架；`devhub-app` 在 M1 只保留占位入口，根 `src/main.rs` 的 hello world 不再作为产品入口；加入固定的 `rust-toolchain.toml`。
2. **M1-02**：实现 `devhub init` 和 `devhub config`，完成根目录校验、`bootstrap.json` 写入和 PATH 选项；将 `devhub.exe` 放入 `<install_root>\bin`；Core 暴露 `init/config/set_path/path_status`。
3. **M1-03**：core 实现 `catalog`、`store`、`error`、`config`，能用测试 manifest 跑通解析、状态读写和 `state.json` 契约。
4. **M1-04**：接入内置 manifest 和来源决策，完成 `list`。
5. **M1-05～M1-09**：下载、校验、解压、安装、adapter、状态闭环。
6. **M1-10**：shim 原型，验证从 `<install_root>\bin` 推导根目录；实现未激活时的 `NotActive` 错误。
7. **M1-11**：PATH 前置加入、只移除 DevHub 条目、广播变更和冲突检测。
8. **M1-12**：卸载编排，覆盖活动版本替换/停用、trash 清理和 shim 回收。
9. **M1-13～M1-15**：CLI 命令、日志、fixture 和测试。
10. **M2-01**：在 core 稳定后实现 `devhub-app`，不反向修改 core 的业务规则。

每一步都应保持 `cargo test` 可运行；不把 UI 编译作为 core/CLI 的前置条件。

## 10. 命名约定

- crate 名：`devhub-core`、`devhub-cli`、`devhub-shim`、`devhub-app`；
- Rust 模块：小写 snake_case，按职责命名，不用 `utils`/`common` 这类无边界模块；
- 运行时 ID：`php`、`python`、`go`、`java`、`nginx`；
- 变体 ID：`nts-x64`、`ts-x64`、`nuget-x64`、`amd64` 等，由 manifest 定义；
- 版本目录：`<version>-<variant>`，例如 `8.3.14-nts-x64`；
- 事件：过去式（`JobStarted`、`StateChanged`），命令：动词（`Install`、`Uninstall`）。

## 11. 首期不做

- 不引入第二个 UI 框架或 Web 前端；
- 不做插件系统、脚本运行时；
- 不做多用户共享安装；
- 不做项目级/目录级切换；
- 不管理 pip/venv、Composer、npm、GOPROXY/GOTOOLCHAIN 等包管理器或生态工具；
- 不把 CLI 做成独立产品，它首先是验收和诊断工具；
- 不在首期拆分更多 crate，除非 shim 体积/启动实测证明必要。

## 12. 评审点

- [ ] 四个 crate 的边界是否清晰？
- [ ] `devhub-shim` 是否应独立成更小的 crate？
- [ ] `devhub-app` 的视图拆分是否足够，是否需要在 M2 前调整？
- [ ] `bootstrap.json` 固定在 `%LOCALAPPDATA%\DevHub` 是否可接受？
- [ ] 是否同意 M1-01 直接把根 crate 改成 workspace？

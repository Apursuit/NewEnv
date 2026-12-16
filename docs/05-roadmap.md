# 路线图

> 状态：草案（待评审）｜最后更新：2026-12-16｜适用阶段：首期（Phase 1）

## 1. 规划原则

1. **里程碑有退出标准**：未达到退出标准不进入下一阶段。
2. **先闭环，后界面**：M1 用 CLI 验证安装/切换/卸载，M2 再做 GPUI。
3. **来源先验证**：M0 的来源矩阵决定首期运行时是否全部保留。
4. **不并行扩范围**：服务进程、hosts 自动写入、数据库初始化、项目级切换不进入首期；Nginx 站点配置（阶段 A）作为已确认的例外，只管理配置、不启停进程。
5. **文档随里程碑更新**：范围变化先改 PROJECT.md，再改实现。

## 2. 里程碑总览

| 里程碑 | 目标 | 预计投入 | 状态 |
|---|---|---|---|
| M0 | 技术验证与来源矩阵 | 2-3 天 | 已完成（GPUI GNU 与中文输入/DPI、来源矩阵、shim 验证通过） |
| M1 | 核心闭环（CLI） | 1-2 周 | 已完成（PHP/Python/Go/Java 闭环、多源测速与续传；Java 11/17/21/25 与 8u514/8u512/8u504 VM 验证通过；全部运行时版本（含 JDK 27/26 与 8u502/8u492/8u482、Python 3.15.3 / 3.5–3.9 legacy 与 2.7.18、Go 1.25.14 / 1.24–1.20 legacy、Node.js 20/18/16/14 legacy）均已通过 VM 验证） |
| M2 | GPUI 桌面 UI | 1-2 周 | 进行中（M2-04 删除与关于页 VM 已验证；概览、日志页、设置页、下载管理页已实现并完成 UI 打磨；Nginx、MariaDB、PostgreSQL、Node.js 等运行时与图标已接入并 VM 验证；Nginx 站点配置阶段 A 已完成；Nginx 站点运行层阶段 B 首版已通过 VM 验证；Tomcat 运行层阶段 A 首版已实现、VM 已验证通过；Caddy 与数据库运行层待做；首启目录选择与来源顺序待做） |
| M3 | 发布硬化 | 约 1 周 | 未开始 |

预计投入按单人全职估算，实际以进展为准；不以日期倒逼范围。

## 3. M0：技术验证与来源矩阵

### 3.1 目标

在写业务代码前，验证三个“可能推翻计划”的假设：

1. GPUI + GPUI Kit 0.13.0 能否在 GNU 工具链下构建、运行、输入中文；
2. PHP/Python/Go 的实际下载来源是否可用，Python 选哪种发行方式；
3. shim 方案能否按文件名解析 active 版本并正确转发。

### 3.2 任务

| 编号 | 任务 | 产出 |
|---|---|---|
| M0-01 | 文档评审；D-01/D-02/D-07～D-16 已确认；确认 D-06；D-03/D-04/D-05 在 M0 验证后决策 | 评审记录、决策更新 |
| M0-02 | GPUI Kit hello world（GNU） | 基于 `gpui-kit =0.13.0` + `gpui-pre 0.3.16`；可运行窗口、构建日志、问题清单 |
| M0-03 | 中文输入/字体/DPI 验证 | 输入法测试记录、截图 |
| M0-04 | release 构建与打包初探 | exe、体积、依赖、失败点 |
| M0-05 | 来源矩阵：PHP/Python/Go 官方 + 镜像 | 下载/校验/解压/运行记录 |
| M0-06 | Python 发行方式对比 | NuGet / PBS / embeddable 结论；只验证 `python.exe` 与布局，pip/venv 不在范围 |
| M0-07 | shim 原型 | 按名称解析、环境变量、退出码、PATH 测试 |
| M0-08 | PHP 可行性结论 | 保留/延期建议 |
| M0-09 | 更新风险与待确认决策 | 风险状态、M1 准入结论 |

### 3.3 退出标准

- [x] GPUI 窗口可运行；中文输入和 DPI 有明确结论（VM 验证通过）；
- [x] 三个运行时各至少一个 artifact 完成“下载 → 校验 → 解压 → 运行验证”；
- [x] Python 发行方式锁定（D-03，只验证 `python.exe` 与布局）；
- [x] PHP 来源有明确结论（D-04：官方可用，无 Windows 二进制镜像）；
- [x] shim 原型在新终端中能正确转发并透传退出码；
- [ ] D-06 已确认（其余已确认项见 [00-index.md](00-index.md) 5.1）；
- [x] R-01/R-02/R-03 已关闭或有明确处置；
- [x] 验证记录写入 [notes/m0-findings.md](notes/m0-findings.md)。

### 3.4 失败处置

- GPUI + GNU 不通过：M2 暂停，M1 继续；由项目所有者决定 UI 方案，不擅自切 MSVC；
- PHP 来源不可用：由项目所有者决定“接受官方源”或“首期延期 PHP”；
- Python 三种方案都不理想：优先保证 `python -V` 可用；pip/venv 不在项目范围，不写入交付承诺。

## 4. M1：核心闭环（CLI）

### 4.1 目标

用 CLI 完成“manifest → 下载 → 校验 → 解压 → 安装记录 → 激活 → 卸载”的完整闭环，不依赖 UI。

### 4.2 任务

| 编号 | 任务 | 说明 |
|---|---|---|
| M1-01 | workspace 与 crate 骨架 | 按 [project-structure.md](02-architecture/project-structure.md) 建立 core / cli / shim / app；加入固定 `rust-toolchain.toml` |
| M1-02 | 初始化与配置 | `devhub init`、`devhub config`；根目录校验、`bootstrap.json`、PATH 选项；`devhub.exe` 放入 `bin` |
| M1-03 | core 基础与状态契约 | `catalog`、`store`、`error`、`config`；`state.json` schema、原子写 |
| M1-04 | manifest 与列表 | 内置 manifest、schema 校验、版本排序、`list` |
| M1-05 | 下载器 | 多源、超时、续传、进度、缓存 |
| M1-06 | 校验与解压 | SHA-256、大小、zip-slip 防护、staging |
| M1-07 | 安装编排 | post-install、原子提交、回滚；只产生“已安装未激活”，不写 active |
| M1-08 | PHP/Python/Go adapter | 按 runtime-adapters 实现命令映射和 post-install |
| M1-09 | 状态闭环 | 安装记录、active、损坏检测、崩溃恢复 |
| M1-10 | shim 二进制 | 解析、环境变量、退出码；未激活返回 `NotActive` |
| M1-11 | PATH 管理 | 前置加入、只移除 DevHub 条目、广播变更、别名/系统冲突检测 |
| M1-12 | 卸载与清理 | 活动版本替换/停用、trash、shim 回收、记录一致性 |
| M1-13 | CLI 命令 | `init` / `config` / `list` / `install` / `use` / `uninstall` / `doctor` |
| M1-14 | 日志与错误分类 | 可定位阶段、来源、路径；`NotActive` 等用户提示 |
| M1-15 | 测试与 fixture | 单元/集成/故障注入 |

### 4.3 CLI 命令（首期）

```text
devhub init --install-root <path> --path=add|skip
devhub config show
devhub config path add|remove
devhub list
devhub install <runtime> <version> [--variant <id>]
devhub use <runtime> <version> [--variant <id>]
devhub unuse <runtime>
devhub uninstall <runtime> <version> [--variant <id>]
devhub doctor
```

`init` 负责首次根目录和 PATH 选择；`install` 只产生“已安装未激活”，不自动激活。`doctor` 用于检查 PATH、shim、状态文件和来源配置，输出可复制的诊断信息。

命令名和参数在实现时可微调，但能力范围不变。

### 4.4 退出标准

- [x] 干净 Windows 11 x64、普通用户，CLI 在默认根目录和自定义根目录各执行一次 `init` 并安装 PHP/Python/Go/Java；
- [x] 安装后状态为“已安装未激活”；显式 `devhub use` 后新终端命令指向 active；
- [x] 选择加入 PATH 和跳过 PATH 两种路径都能完成安装；
- [x] 卸载非活动版本；活动版本“选择替代版本”和“卸载并停用”两种路径都验证；
- [x] 目录/记录/PATH/shim 一致；最后一个版本卸载后 shim 移除；
- [x] 校验失败、断网、磁盘不足、文件占用不破坏已有安装；
- [x] P0 核心用例通过；
- [x] 错误信息可定位失败阶段和来源（文件日志并入 M3）。

## 5. M2：GPUI 桌面 UI

### 5.1 目标

在 M1 的 core 之上实现首期 UI，覆盖安装、激活、切换、卸载主流程，并加入 Nginx 站点配置（阶段 A）。

### 5.2 任务

| 编号 | 任务 | 说明 |
|---|---|---|
| M2-01 | 应用骨架 | 窗口、主题、侧边栏 |
| M2-02 | 运行时/版本列表 | 状态、变体、已安装未激活/已激活标记；PHP / Python / Go / Java / Nginx / Tomcat / Caddy / MariaDB / PostgreSQL / SQLite / Node.js / MySQL / LLVM MinGW |
| M2-03 | 安装流程 | 确认、进度、来源、取消、错误；成功后为未激活 |
| M2-04 | 激活/切换/卸载 | 显式激活、替代版本/停用、占用提示、新终端提示 |
| M2-05 | 首启与设置 | 安装根目录选择/校验/展示、PATH 选择、来源顺序、重新加载本地清单 |
| M2-06 | 事件桥接 | core 事件 → UI 状态 |
| M2-07 | 中文输入/DPI | 实测并修复 |
| M2-08 | UI 测试 | 主流程手动/集成测试 |
| M2-09 | Nginx 站点配置（阶段 A） | 站点 CRUD、启用清单、配置生成/校验/回滚；不启停 Nginx/php-cgi |

### 5.3 退出标准

- [ ] 仅用 UI 可完成全部已收录运行时的安装/激活/切换/卸载；
- [ ] 安装后显示“已安装未激活”，显式激活后才生效；
- [ ] 首启可选择默认/自定义安装根目录，并选择加入/跳过 PATH；
- [ ] 进度、来源、错误、日志入口完整；
- [ ] Nginx 站点配置（阶段 A）完成新建/编辑/启停/删除与失败回滚；
- [ ] 中文输入、125%/150% DPI 正常；
- [ ] 关闭窗口/任务中的行为明确，不损坏状态；
- [ ] 与 CLI 行为一致（同一 core）。

## 6. M3：发布硬化

### 6.1 目标

在干净环境可重复发布，异常可恢复，文档与实现一致。

### 6.2 任务

| 编号 | 任务 | 说明 |
|---|---|---|
| M3-01 | 首启 PATH 引导与修复 | 加入/移除、系统冲突提示 |
| M3-02 | 崩溃恢复与 trash 清理 | 启动扫描、未登记版本处理 |
| M3-03 | 错误文案与日志导出 | 用户可行动 |
| M3-04 | 打包 | portable zip 优先；签名后续 |
| M3-05 | 干净 VM 矩阵 | E-01/E-02/E-03/E-04 |
| M3-06 | 发布检查 | P0 全过，风险关闭/接受 |
| M3-07 | 文档更新 | 与实现一致 |

### 6.3 退出标准

- [ ] 干净 Win11 x64 一次通过完整流程；
- [ ] Win10 22H2 / Win11 23H2 主流程通过；
- [ ] 无 UAC、不修改系统级 PATH、无软链接；
- [ ] 所有 P0 用例通过，P1 有豁免记录；
- [ ] 发布包可解压即用，卸载/清理说明完整；
- [ ] 已知风险有记录和缓解措施。

## 7. 后续版本（不在首期承诺内）

按优先级候选：

1. 更多运行时（其他 Java vendor、未收录运行时等）；
2. 远程 manifest 更新 + 签名；
3. 项目级/目录级版本切换（`DEVHUB_<RUNTIME>_VERSION` 或项目配置）；
4. 服务/端口/hosts 与站点进程管理（阶段 B；需单独设计与权限模型）；Nginx 站点配置阶段 A、Nginx 站点运行层阶段 B 首版与 Tomcat 运行层阶段 A 首版已实现；
5. DevHub 自动更新；
6. ARM64；
7. 主题/多语言/更多 UI 能力。

站点能力的阶段划分（未定稿）：阶段 B 候选为 Nginx/php-cgi 进程启停、重载与状态显示；阶段 C 候选为伪静态模板、HTTPS、站点级 php.ini。阶段 A 只管理配置；阶段 B 首版运行层（全局单 Nginx 版本、顶部统一运行状态与启停、切换版本事务回滚、每站点独立 php-cgi、Job Object 生命周期、失败回滚）已于 2026-12-16 通过 VM 验证。Tomcat 运行层阶段 A 首版也已实现（全局单版本、Java 兼容检查、只读端口检测、异步启停与状态、打开 webapps/conf/logs），已于 2026-12-16 通过 VM 验证。站点列表与弹窗交互已完成最新 UI 打磨（两行布局、状态小方块、固定列宽、统一弹窗）。

这些方向只作为背景，不进入首期范围；需要时先更新 PROJECT.md。

## 8. 关键路径与依赖

```text
文档评审
  → M0（GPUI GNU、来源矩阵、Python 选型、shim）
    → M1（core + CLI + 四运行时）
      → M2（GPUI UI）
        → M3（发布硬化）
```

关键依赖：

- M0 的 PHP 结论决定首期运行时集合；
- M0 的 Python 结论决定 adapter 和 manifest；
- M0 的 GPUI GNU 结论决定 M2 是否能按计划开始；
- M1 的 core 事件模型决定 M2 的实现成本。

## 9. 变更管理

- 首期范围变化：先改 PROJECT.md，再改本文和 scope.md；
- 决策变化：新增/更新 ADR，不覆盖历史；
- 里程碑延期：记录原因和影响，不通过压缩测试来“按时”；
- 降级：更新 README/PROJECT/docs，明确告知用户。

# 文档导航

第一次使用看 [README](../README.md)。准备改代码时先看[当前范围](../PROJECT.md)，再按任务选一条路径。

| 任务 | 先看 | 深入或验证 |
| --- | --- | --- |
| 定位代码、排查性能问题 | [源码导航与调优](02-architecture/project-structure.md) | [状态和文件位置](02-architecture/overview.md) |
| 新增版本、切换下载源 | [清单与下载](02-architecture/manifest.md) | [适配器差异](02-architecture/runtime-adapters.md) |
| 修改安装、启用或卸载 | [核心流程](02-architecture/overview.md) | [用户故事与验收](01-product/scope.md) |
| 调整桌面交互 | [界面行为](03-ux/flows.md) | [GPUI 本地参考](reference/README.md) |
| 排查数据库启动、改密或切版 | [MySQL](03-ux/mysql.md) · [PostgreSQL](03-ux/postgresql.md) | [MariaDB 与旧目录迁移](03-ux/mariadb.md) |
| 回归网站功能 | [Nginx 配置](04-quality/phase-a-vm-checklist.md) | [Nginx 运行](04-quality/phase-b-vm-checklist.md) · [Tomcat](04-quality/tomcat-vm-checklist.md) |
| 安排开发与发布 | [路线图](05-roadmap.md) | [测试矩阵](04-quality/test-matrix.md) · [风险](04-quality/risks.md) |

## 设计依据

| 编号 | 决策 | 状态 |
|---|---|---|
| [ADR-0001](adr/0001-core-ui-separation.md) | 核心逻辑与 UI 分离，CLI 先行 | 已接受（项目所有者决定） |
| [ADR-0002](adr/0002-manifest-first.md) | manifest 驱动，不在 UI 中实时抓取官网 | 已接受（项目所有者决定） |
| [ADR-0003](adr/0003-shim-and-single-path-dir.md) | 单一 shim 目录 + active 配置，不建软链接 | 已接受（项目所有者决定） |
| [ADR-0004](adr/0004-gnu-toolchain-constraint.md) | 首期使用 GNU 工具链，不使用 MSVC | 已接受（项目所有者决定） |
| [ADR-0005](adr/0005-per-user-install-root.md) | 安装根目录由用户选择，默认 `%LOCALAPPDATA%\DevHub` | 已被 ADR-0006 取代 |
| [ADR-0006](adr/0006-installer-single-directory.md) | 安装器选择单目录，程序与开发环境同目录，`bootstrap.json` 放在安装目录 | 已接受（项目所有者决定） |

## 追溯与维护

- [长期方向](01-product/vision.md)记录候选能力。[历史变更](history/changes.md)、[早期决策和验收](history/milestones.md)、[M0 验证](notes/m0-findings.md)用于追溯。
- 改版本或来源时更新[清单](../assets/manifests/manifest.json)。安装包校验依据在 [notes](notes/)。
- 改用户可见行为时同步对应流程。范围变化写入 PROJECT，待办更新路线图，实测结果写到对应验收页，标明环境、版本和实际操作。

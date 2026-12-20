# 架构与数据位置

[按问题定位源码](project-structure.md) · [清单与下载](manifest.md) · [运行时差异](runtime-adapters.md)

## 从界面到磁盘

| 入口 | 职责 | 关键边界 |
| --- | --- | --- |
| `devhub-app` | GPUI 事件、后台任务、视图和通知 | 展示状态，通过 core 变更安装和配置 |
| `devhub-cli` | 初始化、命令行操作、按可执行文件名进入 shim | 与 GUI 共用配置和安装记录 |
| `devhub-core` | 解析清单、下载、校验、解压、版本选择、进程管理 | 不依赖 GPUI。磁盘状态和系统生效逻辑集中在这里 |
| `devhub-shim` | 独立 shim 的工程入口 | 当前排查命令转发时先看 CLI 和 core 的 shim 分支 |

## 文件归属

程序目录、`bootstrap.json` 和开发环境根目录合一。安装器默认装在 `%LOCALAPPDATA%\NewEnv`，也允许用户改到其他本地固定磁盘目录；首次打开 GUI 时若缺少 `bootstrap.json`，自动在当前程序目录初始化并写入 `<install_root>\bootstrap.json`。下表均相对于该根目录。

| 位置 | 内容与排查要点 |
| --- | --- |
| `bootstrap.json` | 位于程序/安装根目录，记录 `schemaVersion` 和当前 `installRoot`；`<install_root>\bin\newenv.exe` 从上一级目录定位它 |
| `installer-init.ini` | 安装器记录的 PATH 选择（仅勾选加入 PATH 时存在），首次 GUI 自动初始化时读取并删除 |
| `config/state.json` | schema 2。检查 `installed`、`active`、命令记录和 `envOwnership`。旧 `javaHome` 读取时迁移 |
| `versions/<运行时>/<版本>-<变体>/` | 解压后的程序。卸载会删除版本目录，存放在里面的用户文件也会受影响 |
| `bin/` | 用户 PATH 的唯一 NewEnv 入口。命令由 shim 转发 |
| `cache/downloads/`、`cache/tmp/` | 安装包、未完成的 `.part` 和临时解压文件 |
| `config/downloads.json`、`config/download-history.json` | 前者是可续传文件快照，后者是界面任务历史。二者不能互相替代 |
| `config/sites.json`、`config/nginx/` | Nginx 站点定义和生成配置。站点不保存全局 Nginx 版本 |
| `config/caddy-sites.json`、`config/caddy/Caddyfile` | Caddy 独立站点定义和生成配置 |
| `config/php/<site-id>/php.ini` | Nginx/Caddy PHP 站点启用独立配置后生成的站点级 `php.ini`；仅由该站点 `php-cgi` 通过 `PHPRC` 使用，删除站点时清理；旧站点首次保存前继续使用 PHP 版本目录的 `php.ini` |
| `data/<引擎>/<版本>/`、`config/<引擎>/<版本>/` | MySQL、MariaDB 和 PostgreSQL 的用户数据与凭据。版本号含补丁段，卸载时保留 |

## 安装、启用和卸载

0. **应用安装与初始化**。安装器选择单一安装目录（默认 `%LOCALAPPDATA%\NewEnv`），只放入 `newenv-app.exe`、`newenv.exe`、`newenv.ico`、许可文件与 `licenses\` 声明，默认勾选加入用户 PATH 和创建桌面快捷方式。首次打开 GUI 自动初始化该目录；卸载时先清理 PATH 与 `JAVA_HOME` 接管记录，再删除整个安装目录及其中的数据。
1. **安装运行时**。用运行时 ID、版本和变体解析安装包。探测来源，下载或续传，校验大小与 SHA-256。解压到临时目录，执行内置安装动作和最小运行验证，再提交版本目录和记录。新增版本不改变当前选择。
2. **启用**。检查安装记录和服务依赖，变更 active。通过 `apply::reconcile` 处理命令和环境变量。新启动的 shim 每次读取选择，已打开的终端需要重新打开才能继承 PATH 变化。
3. **停用与卸载**。停用清除选择，保留文件。卸载前检查引用和占用。共享命令仍有其他提供者时保留入口。Java 仅在当前值仍由 NewEnv 管理时恢复原值。

## JSON 写入与恢复

- GUI 和 CLI 通过 core 写入。修改安装状态走 `state_writer`，持锁后重读、修改、保存。站点提交前检查旧快照或在锁内重读。下载历史按整份快照保存。
- 同目录的 `.lock` 文件可长期存在，进程退出会释放锁。等待约 3 秒仍未取得锁则返回错误。写入时先同步临时文件，再直接替换目标。原子性限于单文件。
- `bootstrap.json`、`state.json`、`sites.json`、`caddy-sites.json` 首次创建时同步生成 `.bak`，后续变更保留上一份可解析的内容。已有文件在新版首次保存时建立备份。主文件缺失或解析失败时，校验备份后恢复。版本不支持或权限不足时停止操作。
- 数据库配置和用户密码沿用原格式，不生成备份。恢复配置不会恢复数据库文件、已卸载程序或外部环境变量。

## 服务与日志

先查 `logs/app.log`、`logs/error.log` 确认操作与时间，再查对应服务日志。应用日志超过 5 MiB 轮转为 `.1`，读取尾部最多 256 KiB，界面取最近 300 行。以下服务日志独立于应用日志。

| 服务 | 配置或生命周期 | 日志 |
| --- | --- | --- |
| Nginx | 受控 include、写前备份、`nginx -t` 校验。运行中切换失败时恢复原配置和版本 | `logs/nginx/<站点 ID>/` |
| Caddy | GUI 与 CLI 使用 pidfile 判断进程，通过管理接口停止或重载 | `logs/caddy/<站点 ID>/` |
| PHP CGI | 按站点分配 FastCGI 端口。Nginx 使用 9000–9100，Caddy 使用 9101–9300 | `logs/phpcgi/<端口>/php-cgi.log` |
| Tomcat | 先核对 Java 兼容性，再检查 `server.xml` 端口。停止优先使用 `shutdown.bat` | Tomcat 版本目录的 `logs/newenv-console.log` |
| MySQL、MariaDB | 按引擎和版本处理初始化、启停与账号。端口监听和账号验证是不同阶段 | `logs/<引擎>/<版本>/`，同时检查错误日志和控制台日志 |

详细验收见[测试矩阵](../04-quality/test-matrix.md)。数据库恢复前先看 [MariaDB 迁移说明](../03-ux/mariadb.md)或 [MySQL 初始化说明](../03-ux/mysql.md)。

# 运行时 Logo 资源来源

> 最后更新：2026-12-15

界面在语言标题左侧显示 24×24 的彩色 Logo。资源均为官方站点提供的 PNG/GIF，处理后以 PNG 嵌入二进制。

| 运行时 | 文件 | 官方来源 | 说明 |
|---|---|---|---|
| PHP | `assets/logos/php.png` | `https://www.php.net/images/logos/elephpant-running-78x48.gif` | PHP 官方 elePHPant 图形；裁切透明边并缩放到 96px 高 |
| Python | `assets/logos/python.png` | `https://s3.dualstack.us-east-2.amazonaws.com/pythondotorg-assets/media/community/logos/python-logo-only.png` | Python Software Foundation 官方“two snakes”Logo；保留原始比例 |
| Go | `assets/logos/go.png` | `https://go.dev/images/favicon-gopher.png` | Go 官方站点 gopher 图形；裁切透明边并缩放到 96px 高 |
| Java | `assets/logos/java.png` | 无（DevHub 自绘） | 咖啡杯示意图，不使用 Oracle 官方 Logo；缩放到 192px |
| Nginx | `assets/logos/nginx.png` | `https://nginx.org/favicon.ico` | 官方 favicon 的 48×48 帧，解析 32bpp DIB 后转为 RGBA PNG，保留透明背景 |
| Tomcat | `assets/logos/tomcat.png` | `https://cdn.jsdelivr.net/gh/devicons/devicon@latest/icons/tomcat/tomcat-original.svg` | devicon 绘制的 Tomcat 彩色图标，经 Chrome 无头渲染为 96×96 RGBA 透明底 |
| Caddy | `assets/logos/caddy.png` | `https://cdn.simpleicons.org/caddy` | Simple Icons 的 Caddy 标志（品牌色 `#1F88C0`），经 Chrome 无头渲染为 96×96 RGBA 透明底 |
| MariaDB | `assets/logos/mariadb.png` | `https://mariadb.org/wp-content/uploads/2026/11/cropped-mariaDB_icon-192x192.png` | 官方站点图标 192×192 RGBA，保留原尺寸与透明背景 |
| PostgreSQL | `assets/logos/postgresql.png` | `https://www.postgresql.org/media/img/about/press/elephant.png` | 官方大象图标 540×557 RGBA，保留原尺寸与透明背景 |
| SQLite | `assets/logos/sqlite.png` | `https://cdn.simpleicons.org/sqlite` | Simple Icons 的 SQLite 标志（品牌色 `#003B57`），经 Chrome 无头渲染为 96×96 RGBA 透明底 |
| Node.js | `assets/logos/nodejs.png` | `https://nodejs.org/favicon.ico` | 实际为 32×32 PNG（绿色六边形），保留原尺寸与透明背景 |
| MySQL | `assets/logos/mysql.png` | `https://cdn.jsdelivr.net/gh/devicons/devicon@latest/icons/mysql/mysql-original.svg` | devicon 绘制的 MySQL 海豚（无字标）；官方源在国内不可达，改用 devicon SVG，经 Chrome 无头渲染为 96×96 RGBA |
| LLVM MinGW | `assets/logos/llvm-mingw.png` | `https://cdn.simpleicons.org/llvm` | LLVM 蝙蝠标志；单色 SVG 改为 LLVM 品牌紫 `#8A6BBE`，经 Chrome 无头渲染为 96×96 RGBA 透明底 |

## 商标与许可

- PHP 名称与 Logo 归 The PHP Group 所有。
- Python 名称与 Logo 是 Python Software Foundation 的商标；使用遵循 PSF Trademark Usage Policy。
- Go 名称与 Logo 归 Google 所有；Go Gopher 由 Renee French 设计，采用 CC BY 4.0 许可。
- Java 是 Oracle 的商标；Temurin 构建由 Eclipse Adoptium 提供。常规 UI 不展示 Oracle 官方 Logo。
- Nginx 名称与 Logo 是 F5, Inc. 的商标。
- Apache Tomcat 名称与 Logo 是 Apache Software Foundation 的商标。
- Caddy 名称与 Logo 用于标识 Caddy 项目（Apache-2.0 许可）。
- MariaDB 名称与 Logo 是 MariaDB Foundation 的商标。
- PostgreSQL 名称与大象 Logo 是 PostgreSQL 社区（PostgreSQL Global Development Group）的商标。
- SQLite 名称与 Logo 用于标识 SQLite 项目；SQLite 软件本身属于公共领域（Public Domain）。
- Node.js 名称与 Logo 是 OpenJS Foundation 的商标。
- LLVM 名称与 Logo 是 LLVM Foundation 的商标；MinGW-w64 是独立开源项目。

关于页的版权与商标区块已按统一要求移除，后续集中管理。若替换或新增 Logo，必须同步更新本文件。

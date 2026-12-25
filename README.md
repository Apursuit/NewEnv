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

NewEnv 帮助 Windows 开发者在本地安装、切换和管理 Python、Node.js、Java、Go、PHP 等开发运行时，同时管理 Nginx、Caddy、Tomcat 站点和 MySQL、MariaDB、PostgreSQL 数据库，开发工具pip、npm、composer、maven配置国内镜像加速。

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

## 功能特性

- **原生轻量**：Rust + GPUI 构建，不依赖 Electron 或 WebView。
- **环境管理**：支持多版本安装、切换与卸载，图形化界面操作。
- **下载加速**：支持国内镜像、多源测速、失败回退、断点续传和 SHA-256 校验。
- **网站管理**：支持静态网站、PHP 网站及 Web 服务管理。
- **数据库管理**：支持数据库初始化、启停、用户管理和多版本数据隔离。
- **开发工具加速**：支持pip、npm、composer、maven开发工具配置国内镜像加速。
- **独立目录**：不捆绑运行时，不注册系统服务，日常使用无需管理员权限。

## 支持的开发环境

| 类别 | 支持的软件 |
| --- | --- |
| 开发环境 | Python、Node.js、Java、Go、PHP、LLVM MinGW |
| Web 服务 | Nginx、Caddy、Tomcat |
| 数据库 | MySQL、MariaDB、PostgreSQL |
| 开放工具 | pip、npm、composer、maven |
| 命令行工具 | SQLite |

## 安装与使用

支持 Windows 10（x64)、Windows 11（x64）。

1. 从 [Releases](https://github.com/Apursuit/NewEnv/releases) 下载安装包。
2. 在环境管理页面选择需要的运行时及版本。
3. 安装并启用后，重新打开终端即可使用。

> 注意：卸载 NewEnv 会删除安装目录中的运行时、
> 配置及数据库数据，请提前备份。

## 源码构建

需要 Rust Windows GNU 工具链，打包需要 Inno Setup 6。

```bash
cargo build --release --workspace -j 1
```

## 文档

- [项目说明](PROJECT.md)
- [开发文档](docs/00-index.md)

欢迎通过 [Issues](https://github.com/Apursuit/NewEnv/issues) 提交问题与建议。

## License

[MIT](LICENSE) © Apursuit

第三方许可证及声明见
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。

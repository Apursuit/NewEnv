# Tomcat 运行层（阶段 A 首版）VM 验证清单

> 对应构建：`target\release\newenv-app.exe`（2026-12-16 22:11，SHA-256 `F4DCC0174D2BF965AAEC8297A0765384D98B74E4FDDCB0896FDDC46C05A96A8F`）
> 状态：VM 已验证通过（2026-12-16）
> 对应用例：[test-matrix.md](test-matrix.md) 的 T-INSTALL-TOMCAT-01 / T-INSTALL-TOMCAT-02 / T-TOMCAT-01
> 范围：全局单 Tomcat 版本、跟随全局 Java 兼容性检查、启动/重启/停止、只读端口检测、打开 webapps/conf/logs、Job Object 清理；不验证 `server.xml` 修改、端口编辑、应用部署。

## 0. 前置准备

- [x] 干净 Windows 11 x64 普通用户环境，不触发 UAC。
- [x] 安装至少一个 Tomcat 版本（建议 9.0.125 或 10.1.63）和兼容的 Java（建议 Java 8 / 11 / 17）。
- [x] 在「环境 → Java」启用 Java；在「网站 → Tomcat」设为默认版本（启用 Tomcat 版本）。
- [x] 确认 8080、8005 未被其它进程占用；记录 `tasklist | findstr /i "java"` 初始状态。
- [x] 备份或确认可还原 `conf/server.xml`（验证过程不修改该文件）。

## 1. 页面与状态

- [x] 「网站 → Tomcat」顶部显示 Tomcat 运行状态条：已安装 Tomcat 版本下拉、已安装 Java 版本下拉、状态（未启用/已停止/启动中/运行中/异常）、Java 兼容要求、HTTP/Shutdown 端口；不显示 PID。
- [x] 网站 → Tomcat 不再显示 Tomcat 版本文列表；版本安装/删除仍在「环境 → Tomcat」。
- [x] Tomcat 下拉只列已安装 Tomcat 版本；Java 下拉只列已安装 Java 版本，修改 Java 下拉等同于修改「环境 → Java」的全局启用 Java，两端保持一致。
- [x] 深色模式下 Tomcat / Java 下拉菜单与页面背景有清晰区分度。
- [x] Tomcat 运行或启动中关闭窗口：弹出退出确认框并列出 Tomcat，取消则留在应用且服务继续运行，确定则停止 Tomcat 后退出；服务未运行时直接退出。
- [x] 状态条提供启动/重启/停止，以及打开 webapps、conf、logs 按钮；Tomcat 运行/启动中时两个下拉禁用；未启用 Tomcat 版本时相应按钮禁用并提示。
- [x] 「环境 → Tomcat」保持版本列表页，不出现运行状态条。

## 2. Java 兼容性检查

- [x] 未启用 Java 时：状态条显示 Java 未启用/错误，启动按钮禁用；点击不启动 Tomcat。
- [x] 当前 Java 不满足 Tomcat 要求时（例如 Tomcat 11 + Java 8，或 Tomcat 7/6/5 + Java 11）：状态条显示兼容错误，启动按钮禁用。
- [x] 在 Tomcat 页 Java 下拉选择兼容 Java（或到「环境 → Java」启用）：错误消失，启动按钮可用；「环境 → Java」同步显示该 Java。
- [x] 启动后确认 Tomcat 实际使用的是当前全局启用的 Java（控制台日志里 `java.version`/Java 路径可核对）。

## 3. 端口只读检测

- [x] 状态条显示从 `conf/server.xml` 解析出的 HTTP（默认 8080）、Shutdown（默认 8005）端口。
- [x] 用外部进程占用 HTTP 端口后点击启动：弹窗提示端口被占用，不启动 Tomcat；释放后可启动。
- [x] 用外部进程占用 Shutdown 端口后点击启动：同样报端口占用。
- [x] 验证过程中 `conf/server.xml` 内容保持不变（校验哈希或修改时间）。
- [x] 若 `server.xml` 无可用 HTTP Connector：状态条展示只读检测错误并禁用启动。

## 4. 启动、访问与停止

- [x] 点击启动：状态变为「启动中」，不阻塞界面；Tomcat 启动完成后变为「运行中」。
- [x] 访问 `http://127.0.0.1:8080/` 出现 Tomcat 默认页；`<tomcat_root>\logs\newenv-console.log` 有启动输出。
- [x] 点击重启：先停止再启动，最终恢复运行中，页面可访问。
- [x] 点击停止：先尝试 `shutdown.bat` 优雅关闭；超时后强制终止；最终状态为「已停止」，`tasklist` 无 Tomcat 启动的 java 进程。
- [x] 运行中强制结束 NewEnv 进程：Job Object 关闭后无残留 Tomcat java 进程。
- [x] 运行中切换「网站 → Tomcat」顶部 Tomcat/Java 下拉、切换「环境 → Tomcat」默认版本、停用当前版本、或删除当前版本：被阻止并提示先停止 Tomcat；停止后可操作。
- [x] 停止后在 Tomcat 页顶部下拉切换 Tomcat 版本或 Java 版本：状态条与兼容性检查立即更新，启动使用新选择。

## 5. 目录与错误

- [x] 点击「打开 webapps / 打开 conf / 打开 logs」分别打开当前 Tomcat 版本对应目录。
- [x] 启动失败（Java 缺失/端口占用/server.xml 损坏/启动退出）时错误弹窗展示原因或控制台日志尾部；状态条显示异常或已停止。
- [x] 手动放一个测试目录/WAR 到 webapps 后通过重启加载，验证手动部署方式可用（NewEnv 不主动修改 webapps/server.xml）。

## 6. 通过标准

- [x] 第 1–5 节全部通过，或失败项有明确记录与豁免。
- [x] 无 PID 展示；启动/重启/停止不阻塞界面；状态最终正确。
- [x] 不修改 `server.xml`、不自动改端口、不自动部署应用。
- [x] NewEnv 退出/崩溃后不残留 Tomcat 进程。

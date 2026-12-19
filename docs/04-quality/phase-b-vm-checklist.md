# Nginx 站点运行层（阶段 B 首版）VM 验证清单

> 当前回归请使用 `logs/nginx/<站点 ID>/` 和 `logs/phpcgi/<端口>/php-cgi.log`。下文旧路径仅对应当时的验收环境。

> 对应构建：`target\release\devhub-app.exe`（2026-12-16 22:11，SHA-256 `F4DCC0174D2BF965AAEC8297A0765384D98B74E4FDDCB0896FDDC46C05A96A8F`）
> 状态：VM 已验证通过（2026-12-16，项目所有者实测）
> 对应用例：[test-matrix.md](test-matrix.md) 的 T-SITE-01 / T-SITE-02 / T-SITE-04
> 范围：验证阶段 B 首版的 Nginx 进程管理、每站点 php-cgi、运行状态与失败回滚；不验证伪静态模板、HTTPS、站点级 php.ini。

## 0. 前置准备

- [x] 干净 Windows 11 x64 普通用户环境，不触发 UAC。
- [x] 安装至少两个 Nginx 版本（建议 1.31.11 与 1.30.9）；在「环境 → Nginx」启用其中一个作为全局版本；PHP 场景安装一个 PHP 版本（建议 8.4.28 NTS x64）。
- [x] 准备静态站点目录（含 `index.html`）和 PHP 站点目录（含 `index.php`，输出可识别文本）。
- [x] 关闭系统中已有的 Nginx/php-cgi 进程，避免端口占用干扰；记录 `tasklist | findstr /i "nginx php-cgi"` 初始为空。
- [x] 记录 `config/sites.json`、`config/nginx/`、`logs/sites/` 初始状态。
- [x] 至少给 VM 打快照。

## 1. 静态站点与保存语义

- [x] 新建/编辑站点弹窗不出现 Nginx 版本选择；新建静态站点（默认不启用）保存：只写配置，不启动 Nginx；顶部状态条显示「已停止」，站点行按钮显示「启用」。
- [x] 点击站点「启用」：只更新配置并校验（Nginx 未运行时不自动冷启动），状态条仍为「已停止」。
- [x] 点击顶部「启动」：先启动所有启用 PHP 站点的 php-cgi（如有），再启动全局 Nginx；状态条显示「运行中」（不显示 PID）；请求站点 `127.0.0.1:<port>` 返回页面。
- [x] 保存/编辑已启用站点（Nginx 当前运行）：自动校验并 reload；修改根目录后刷新页面看到新内容。
- [x] 点击顶部「重启」：Nginx 进程重启（PID 变化），页面恢复后保持可访问。
- [x] 若还有其它启用站点：点击站点「禁用」后 Nginx 保持运行但该站点不再提供页面；`config/nginx/sites/<id>.conf` 仍保留；`enabled.conf` 已移除该站点。
- [x] 禁用/删除最后一个启用站点：先移除站点配置，再自动停止 Nginx；状态条变为「已停止」；`tasklist` 无 nginx 残留。
- [x] 再次点击站点「启用」后点击顶部「启动」：站点恢复访问。
- [x] 点击顶部「停止」：Nginx 先停止，随后所有受管 php-cgi 停止，状态条显示「已停止」。
- [x] 删除站点仍弹出确认；确认后 `.conf`、日志目录与 `sites.json` 条目移除；无残留进程。
- [x] 没有启用站点时点击顶部「启动」（保持现状）：按当前全局 Nginx 版本的 `conf/nginx.conf` 默认 server 启动，监听 80、root 为 `<install_root>\versions\nginx\<版本>-windows-x64\html`；若 80 被占用则启动失败并弹窗报错。

## 2. PHP 站点与 php-cgi

- [x] 新建 PHP 站点并启动：`php-cgi.exe` 进程独立运行，监听阶段 A 持久化的 `127.0.0.1:<port>`（`Get-NetTCPConnection` 可核对）；Nginx 同时运行。
- [x] 请求 `http://127.0.0.1:<port>/index.php` 返回 PHP 执行结果，不是源码。
- [x] `logs/sites/<id>/php-cgi.log` 存在，包含启动记录或 PHP 输出。
- [x] 两个 PHP 站点分别启动：各自有独立 php-cgi PID 与 FastCGI 端口（9000–9100 内）；互不占用。
- [x] 停用 PHP 站点：Nginx reload 移除站点后该站点 php-cgi 停止；其他站点不受影响。
- [x] 编辑已启用 PHP 站点的 PHP 版本并保存：旧 php-cgi 停止，新版本 php-cgi 在持久化端口启动，页面正常。
- [x] 关闭 PHP 开关并保存：php-cgi 停止；站点 `.php` 请求返回 404。
- [x] 删除 PHP 站点：php-cgi 先停止，日志目录可正常删除，无残留进程。

## 3. 全局 Nginx 状态与版本切换

- [x] 「网站 → Nginx」顶部只显示一条全局 Nginx 状态（已安装 Nginx 版本下拉、运行中/已停止/异常、启动/重启/停止按钮），不显示 PID，不列出全部已安装版本。
- [x] Nginx 版本下拉只列已安装 Nginx 版本，选中值与「环境 → Nginx」一致；切换后两端同步显示新版本。
- [x] 深色模式下 Nginx 版本下拉菜单与页面背景有清晰区分度。
- [x] Nginx 运行中关闭窗口：弹出退出确认框并列出 Nginx，取消则留在应用且服务继续运行，确定则停止 Nginx 后退出；服务未运行时直接退出。
- [x] 站点行只有「编辑 / 启用或禁用 / 删除」三个按钮，不显示 Nginx 版本、运行中标记、PHP 进程状态或 PID，仅保留域名、PHP 版本摘要或「静态站点」、根目录。
- [x] 未启用全局 Nginx 版本时：状态条显示「未启用」并提示到「环境 → Nginx」启用，启动/重启/停止按钮禁用；新建站点被提示阻止。
- [x] 站点运行时在「网站 → Nginx」顶部下拉切换另一个已安装 Nginx 版本（或在「环境 → Nginx」启用）：自动用新版本校验现有站点配置，停止旧 Nginx 并启动新 Nginx，原站点继续可访问，顶部状态条显示新版本运行中。
- [x] 切换全局 Nginx 版本时若新版本配置校验失败（例如临时破坏新版本 `conf/nginx.conf`）：切换被拒绝，旧版本 Nginx 继续运行，原站点仍可访问。
- [x] Nginx 未运行时切换全局版本：只更新全局版本并校验配置（有站点时），不自动启动 Nginx；点击顶部启动后使用新全局版本。
- [x] 仍有站点时在「环境 → Nginx」停用当前全局版本或在卸载页卸载当前全局版本：被阻止并提示先切换版本或删除站点；切换到另一版本后原版本可停用/卸载。
- [x] 「环境 → Nginx」保持原版本页，不出现站点运行状态或站点控制。

## 4. 端口占用、启动顺序与失败回滚

- [x] 用外部进程占用某 PHP 站点的 FastCGI 端口后启动站点：出现持久错误弹窗并说明端口被占；不启动 Nginx，不产生半启动状态；`sites.json` 中的持久化端口未被改写。
- [x] 释放占用后重试：站点可正常启动。
- [x] 顶部启动全局 Nginx 时，顺序为所有启用 PHP 站点的 php-cgi 先就绪、Nginx 后启动（可用任务管理器/进程监控观察）；站点禁用时先 reload Nginx 移除站点，再停止 php-cgi；顶部停止时先 Nginx 后全部 php-cgi。
- [x] 运行中编辑站点使运行层失败时：配置文件和运行状态回滚到操作前，错误弹窗展示完整信息。
- [x] 站点保存/编辑不改变全局 Nginx 版本；切换全局版本只通过「环境 → Nginx」并遵循第 3 节的事务切换规则。

## 5. 进程生命周期安全

- [x] 运行中强制结束 DevHub 进程（任务管理器结束进程）：`tasklist | findstr /i "nginx php-cgi"` 不残留对应进程（Job Object close 清理）。
- [x] 正常关闭 DevHub：同样不残留由 DevHub 启动的 Nginx/php-cgi。
- [x] 手动启动同版本 Nginx（外部进程）后点击站点启动：不误杀来源不明的外部进程；DevHub 只管理自己启动的进程。
- [x] 用其它进程占用站点监听端口后启动 Nginx：报错并保留外部进程，不强制终止。
- [x] 检查停止/删除后对应 nginx/php-cgi 进程确实结束（任务管理器进程数与 `tasklist` 对照），页面顶部状态条不显示 PID。

## 6. 日志与错误展示

- [x] `logs/sites/<id>/php-cgi.log` 有 php-cgi stdout/stderr（含 DevHub 启动标记行）。
- [x] Nginx 配置错误/启动失败时错误弹窗展示 `nginx -t` 或 error.log/runtime log 的完整尾部；顶部状态条显示「异常」或恢复「已停止」。
- [x] 关闭错误弹窗后顶部状态条状态正确，可重试启动/重启。
- [x] `logs/app.log` / `logs/error.log` 记录站点启动、重启、停用、停止与失败日志。

## 7. 通过标准

- [x] 第 1–6 节全部通过，或失败项有明确记录与豁免。
- [x] 启动/停止顺序正确；失败不留下半启动状态或孤儿进程。
- [x] 每站点 php-cgi 端口持久化且不会被自动改写。
- [x] 删除仍保留确认；保存/编辑/启动/重启/停用不重新引入 diff 或二次确认。
- [x] 「环境 → Nginx」版本页布局不变；切换全局版本会校验并事务切换运行中的站点，失败回滚。

## 8. 需留存证据

- 网站 → Nginx 页面截图（顶部 Nginx 状态条、站点行仅编辑/启用禁用/删除，确认无 PID、无版本平铺列表）；
- PHP 站点访问成功与 `tasklist` 中 nginx/php-cgi PID/端口的对照；
- 端口占用失败弹窗与回滚前后 `sites.json`/`enabled.conf` 比对；
- 强制结束 DevHub 后的 `tasklist` 结果；
- `logs/sites/<id>/php-cgi.log` 片段。

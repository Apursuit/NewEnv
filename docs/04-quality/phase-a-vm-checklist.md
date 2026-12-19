# Nginx 站点配置（阶段 A）VM 验证清单

> 当前回归请使用 `logs/nginx/<站点 ID>/` 和 `logs/phpcgi/<端口>/php-cgi.log`。下文旧路径仅对应当时的验收环境。

> 对应构建：`target\release\devhub-app.exe`（阶段 A 完成时构建；阶段 B 已将站点级 Nginx 版本收敛为全局单版本，回归请以 [phase-b-vm-checklist.md](phase-b-vm-checklist.md) 为准）
> 对应用例：[test-matrix.md](test-matrix.md) 的 T-SITE-01 / T-SITE-02 / T-SITE-03
> 范围：只验证站点配置生成、校验、回滚与 UI；**不验证** Nginx/php-cgi 进程启停，DevHub 也不自动重载 Nginx。

## 0. 前置准备

- [ ] 干净 Windows 11 x64 普通用户环境，不触发 UAC（“修改 hosts”按钮除外）。
- [ ] 已安装至少一个 Nginx 版本；PHP 站点另装一个 PHP 版本。
- [ ] 准备静态站点目录（含 `index.html`）和 PHP 站点目录（含 `index.php`）。
- [ ] 记录以下路径的初始内容，便于失败时比对：
  - `<install_root>\config\sites.json`
  - `<install_root>\config\nginx\sites\`
  - `<install_root>\config\nginx\enabled.conf`
  - `<install_root>\config\nginx\backups\`
  - `<install_root>\logs\sites\`
- [ ] 建议先给 VM 打快照；至少先备份 `config\sites.json` 与 `config\nginx\`。

## 1. 根目录可点击与 hover

- [ ] 浅色主题：悬停根目录时出现主题色半透明背景、前景色文字、下划线和手型光标。
- [ ] 深色主题：同样清晰，文字没有变暗或看不清。
- [ ] 悬停提示为“在资源管理器中打开”。
- [ ] 点击根目录，资源管理器打开该目录。
- [ ] 临时改名/删除目录后再点击：消息条报错，应用不崩溃。
- [ ] 只有根目录可点击；`ip:port` 仍是纯文本，不响应点击。

## 2. 新建站点（直接保存）

- [ ] 新建静态站点：默认不启用，入口选 `index.html`，保存。
- [ ] **不出现 diff 预览，不出现二次确认**，直接写入并校验。
- [ ] 成功后站点出现在列表，生成 `config\nginx\sites\<id>.conf` 与 `logs\sites\<id>\`。
- [ ] 未启用站点不出现在 `enabled.conf`。
- [ ] 重复 `ip:port`、同端口域名冲突、非法的根目录/域名等被阻止保存，错误显示在表单内且不随滚动消失。

## 3. 编辑站点（直接保存）

- [ ] 修改名称、根目录、域名、入口文件后保存。
- [ ] **不出现 diff 预览，不出现二次确认**，列表与 `.conf` 立即更新。
- [ ] 编辑失败时表单保持打开，错误在滚动区外固定显示。

## 4. 启动 / 停用（直接执行）

- [ ] 点击「启动」：无确认弹窗，直接写入；`sites.json` 的 `enabled` 变为 `true`，`enabled.conf` 加入该站点。
- [ ] 启动成功提示包含“请手动重载 Nginx”，不声称站点已经对外生效。
- [ ] 点击「停用」：无确认弹窗，直接写入；`sites.json` 的 `enabled` 变为 `false`，`enabled.conf` 移除该站点。
- [ ] 停用前后站点 `.conf` 字节不变；日志目录保留。
- [ ] Nginx 本来没运行时，启动/停用仍应成功（只做配置校验，不检查进程）。
- [ ] disabled 站点上「重启」「停用」为禁用态；enabled 站点上「启动」为禁用态。

## 5. 重启（重建配置）

- [ ] 点击「重启」：无确认弹窗，不改变启用状态，重新生成该站点 `.conf` 并执行 `nginx -t`。
- [ ] 成功提示包含“请手动重载 Nginx”。
- [ ] 手动改动站点 `.conf` 后点「重启」，文件被重新生成的配置覆盖。
- [ ] 该操作不会启动、停止或重载 Nginx 进程。

## 6. 删除（保留确认）

- [ ] 点击「删除」仍弹出确认。
- [ ] 取消后不删除任何文件。
- [ ] 确认后移除站点 `.conf`、`logs\sites\<id>\`、`sites.json` 条目，并更新 `enabled.conf`。
- [ ] 删除失败时显示持久错误弹窗，并重新加载列表，界面与磁盘一致。

## 7. 失败与回滚

### 方案 A：让 `nginx -t` 无法执行（推荐）

1. 关闭所有 Nginx 进程。
2. 在所选 Nginx 版本目录把 `nginx.exe` 临时改名为 `nginx.exe.bak`。
3. 在站点上点「启动」或「重启」。

- [ ] 出现持久错误弹窗，标题为操作失败，正文包含完整错误文本。
- [ ] 弹窗可拖动标题栏、可关闭，长文本可滚动。
- [ ] 弹窗提示“操作失败，已尝试自动回滚配置。”
- [ ] `sites.json`、`enabled.conf`、站点 `.conf` 与操作前一致。
- [ ] 把 `nginx.exe.bak` 改回后重试成功。

### 方案 B：制造 `nginx -t` 语法错误

1. 备份 `conf\nginx.conf`。
2. 在受控 include 标记块**之外**加入一条非法指令（例如 `invalid_directive;`）。
3. 点「启动」或「重启」。

- [ ] 错误弹窗展示 `nginx -t` 的完整输出。
- [ ] 站点相关文件回滚到操作前；`sites.json` 未部分更新。
- [ ] 手动编辑的全局非法指令仍保留（不属于 DevHub 回滚范围），测试后从备份恢复 `nginx.conf`。
- [ ] `config\nginx\backups\` 中可见本次 `nginx.conf` 备份。

## 8. 方案 B 文件布局

- [ ] 每个站点始终存在 `config\nginx\sites\<id>.conf`，即使处于停用状态。
- [ ] `enabled.conf` 只包含已启用站点的 include 行。
- [ ] 对应 Nginx 版本的 `conf\nginx.conf` 受控块 include 的是 `enabled.conf`，不是 `sites/*.conf`。
- [ ] 用旧版 `sites/*.conf` include 配置升级后，首次启动/停用会自动迁移为 `enabled.conf` 块。
- [ ] `config\nginx\tmp\` 不残留大量临时校验文件。
- [ ] 全流程没有自动启动、停止或重载 Nginx/php-cgi。

## 9. 列表约束

- [ ] 不允许重复 `ip:port`。
- [ ] 列表不显示 FastCGI 端口；新建/编辑页只读显示自动分配的 9000–9100 端口。
- [ ] 站点行采用两行布局：首行名称前显示绿色（启用）/灰色（禁用）小方块，名称过长单行省略并悬停显示完整名称，右侧编辑/启用禁用/删除按钮固定宽度不收缩。
- [ ] 次行地址列固定宽度（按最长 `ip:port`、约 21 字符，如 `aaa.bbb.ccc.ddd:eeeee`），有域名优先显示域名、无域名显示 `ip:port`，超出截断并悬停显示完整内容。
- [ ] 地址列后为固定宽度 PHP 版本（`PHP8.x`，PHP 与版本号间无空格）或「静态站点」徽标，再后为可点击根目录；路径过长省略并悬停显示完整路径，不同站点的路径列左侧对齐。

## 10. 版本卸载保护

- [ ] 站点引用的 Nginx 版本无法卸载，提示中列出站点名称。
- [ ] 站点引用的 PHP 版本无法卸载，提示中列出站点名称。
- [ ] 删除引用站点后，对应版本可以正常卸载。

## 11. 通过标准

- [ ] 第 1–10 节全部通过，或失败项有明确记录与豁免。
- [ ] 新建/编辑/启动/重启/停用全程没有 diff 预览和二次确认。
- [ ] 仅删除保留确认。
- [ ] 任一步失败都不产生半启用状态，文件回滚且错误可见。
- [ ] 没有自动进程控制或自动重载。

## 12. 需要留存的证据

- 浅色/深色根目录 hover 截图；
- 错误弹窗截图（含完整 `nginx -t` 输出）；
- 表单错误固定显示截图；
- 删除确认截图；
- 失败前后 `sites.json`、`enabled.conf`、站点 `.conf`、`nginx.conf` 的比对结果；
- `logs\app.log` 与 `logs\error.log` 相关片段；
- `devhub-app.exe` 的 SHA-256：

```powershell
Get-FileHash .\target\release\devhub-app.exe -Algorithm SHA256
```

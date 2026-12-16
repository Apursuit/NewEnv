# Manifest 设计

> 状态：草案（待评审）｜最后更新：2026-12-16｜适用阶段：首期（Phase 1）

## 1. 目的

Manifest 是 DevHub 的“可用版本清单”，描述：

- 有哪些运行时、版本、变体；
- 每个变体对应哪个压缩包；
- 从哪些 URL 下载、优先级如何；
- 压缩包大小、SHA-256、解压布局；
- 安装后需要执行哪些内置配置动作。

首期采用**随应用分发的基线 manifest**；远程更新与签名校验放到后续版本。

manifest 和 adapter 是 DevHub 的内部实现：用户不需要提供或编辑 manifest，也不需要为包管理器编写 manifest。manifest 只描述运行时本体的版本、来源和安装数据，不描述 pip/venv、Composer 等包管理器。

## 2. 设计原则

1. **数据与代码分离**：版本、URL、校验值是数据；安装配方是代码（adapter）。
2. **不可变 artifact**：同一个版本/变体的压缩包内容不应变化；变化视为新 artifact。
3. **多来源**：同一 artifact 可配置多个 URL，按优先级回退。
4. **必校验**：每个 artifact 必须有 SHA-256 和大小。
5. **不执行清单中的任意脚本**：`postInstall` 只能引用代码中预定义的动作 ID。
6. **可校验**：加载时做 schema 和语义校验，坏清单直接拒绝，不带病运行。

## 3. Schema v1

### 3.1 顶层结构

```json
{
  "schemaVersion": 1,
  "generatedAt": "2026-12-11T00:00:00Z",
  "runtimes": {
    "php": {
      "displayName": "PHP",
      "homepage": "https://windows.php.net/",
      "versions": []
    }
  }
}
```

### 3.2 版本与变体

```json
{
  "version": "8.3.14",
  "channel": "stable",
  "variants": [
    {
      "id": "nts-x64",
      "arch": "x64",
      "flavor": "nts",
      "displayName": "PHP 8.3.14 (NTS, x64)",
      "artifact": {
        "archive": "zip",
        "stripPrefix": "",
        "size": 30123456,
        "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "sources": [
          {
            "id": "official",
            "url": "https://windows.php.net/downloads/releases/php-8.3.14-nts-Win32-vs16-x64.zip",
            "priority": 10,
            "region": "global"
          },
          {
            "id": "mirror-cn",
            "url": "https://example.invalid/php-8.3.14-nts-Win32-vs16-x64.zip",
            "priority": 20,
            "region": "cn"
          }
        ],
        "postInstall": ["php-ini-development"]
      }
    }
  ]
}
```

### 3.3 字段说明

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `schemaVersion` | int | 是 | 首期为 `1`；不兼容变更时递增 |
| `generatedAt` | string | 是 | RFC 3339 时间，便于排查清单新旧 |
| `runtimes` | object | 是 | key 为运行时 ID：`php` / `python` / `go` / `java` / `nginx` / `mariadb` / `postgresql` / `nodejs` |
| `runtimes.*.displayName` | string | 是 | 界面显示名 |
| `runtimes.*.homepage` | string | 否 | 官方主页，便于展示来源 |
| `versions` | array | 是 | 版本列表，按语义版本降序展示 |
| `version` | string | 是 | 规范化版本号，不带 `v` 前缀 |
| `channel` | string | 是 | `stable` / `lts` / `prerelease` / `legacy` |
| `variants` | array | 是 | 至少一个变体 |
| `variant.id` | string | 是 | 同一版本内唯一，如 `nts-x64` |
| `variant.arch` | string | 是 | 首期仅 `x64`；预留 `arm64` |
| `variant.flavor` | string | 是 | 运行时自定义：PHP `nts`/`ts`；Python 发行方式；Go `default`；Java `jdk` |
| `variant.displayName` | string | 是 | 界面显示名 |
| `artifact.archive` | string | 是 | `zip` 或 `tar.gz` |
| `artifact.stripPrefix` | string | 否 | 解压时去掉的顶层目录，如 `go/`；空表示无 |
| `artifact.size` | int | 是 | 压缩包字节数 |
| `artifact.sha256` | string | 是 | 64 个字符的小写十六进制 |
| `artifact.sources` | array | 是 | 至少一个来源 |
| `source.id` | string | 是 | 来源标识，如 `official`、`mirror-cn` |
| `source.url` | string | 是 | HTTPS URL |
| `source.priority` | int | 是 | 数字越小越优先 |
| `source.region` | string | 否 | `global` / `cn`，用于展示和筛选 |
| `artifact.postInstall` | array | 否 | 内置动作 ID 列表，未知 ID 视为清单错误 |

> 说明：JSON 字段使用 camelCase；Rust 内部模型使用 snake_case，序列化时做映射。首期一个变体只对应一个 artifact；字段仍用单对象，避免过度设计。后续如需多 artifact（如不同压缩格式），再升级 schema。

## 4. 版本与变体规则

### 4.1 版本号

- 使用点分数字：`8.3.14`、`3.12.8`、`1.23.4`；
- Java 8 使用 `8u514-b01` 形式；排序需把 `u`、`_`、`-` 视为分隔符，并保持 `8u514 > 8u512 > 8u504`；
- 允许后缀（预发布）：`3.13.0rc1`、`1.24beta1`，但 `channel` 必须标为 `prerelease`；
- 排序按数字段比较，预发布低于同版本正式版；
- 展示与目录名使用规范化后的字符串。

### 4.2 变体

| 运行时 | 变体维度 | 首期建议 |
|---|---|---|
| PHP | `flavor`: `nts` / `ts`；`arch`: x64 | 默认 NTS x64；TS 作为可选变体 |
| Python | `flavor`: 发行方式（`nuget` / `pbs` / `embeddable`）；`arch`: x64 | 由 M0 决定默认发行方式 |
| Go | `arch`: x64 | 默认 amd64；ARM64 后续 |
| Java | `flavor`: `jdk`；`arch`: x64 | `temurin-x64`；JDK 8 / 11 / 17 / 21 / 25 / 26 / 27 |
| Nginx | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| MariaDB | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| PostgreSQL | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| Node.js | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| MySQL | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| LLVM MinGW | `flavor`: `windows`；`arch`: x64；UCRT 运行时 | `windows-x64` |

同一 `(runtime, version)` 下 `variant.id` 必须唯一。安装目录名使用 `version-variant`。

## 5. 来源选择、回退与续传

### 5.1 默认顺序

- 同一 artifact 的多个来源在安装前**并行探测**：各发一个 `Range: bytes=0-524287` 请求，读到 512 KB 或 1.5 秒即停，最多等 4 秒；
- 按实测吞吐从高到低排序；吞吐相同则 `priority` 小的优先；
- 探测失败的来源排在最后，仍作为兜底尝试，不直接丢弃；
- 只有多个来源时才探测；单来源（如 PHP、JDK 8u512/8u504）直接使用，不额外消耗流量；JDK 26/27 与 8u502/8u492/8u482 为 gh-proxy 代理优先、官方源回退。

### 5.2 回退判定

以下情况切换到下一来源：

- DNS/连接失败、TLS 失败；
- 连接超时或请求超时；
- HTTP 404/403/5xx；
- 下载完成但大小不符或 SHA-256 不符。

### 5.3 超时与重试

- 探测：连接 3 秒、整体 4 秒；
- 下载：连接 10 秒、单次请求整体 120 秒；超时后保留 `.part`，下一次尝试从已有字节续传；
- 每个来源最多 2 次尝试（网络类错误），重试从 `.part` 已有字节继续；
- 续传时校验 `Content-Range` 的起始偏移和总大小；服务器返回的偏移或总大小与 manifest 不符时丢弃 `.part` 重新下载；
- 整包下载时用 `Content-Length` 与 manifest 大小比对，不一致直接换源，不把错误文件读完；
- 所有来源失败后，返回汇总错误，包含每个来源的失败原因。

### 5.4 断点续传

- `.part` 文件固定在 `cache/downloads/<file_name>.part`；
- 有 `.part` 时用 `Range: bytes=<len>-` 续传；
- 服务器忽略 Range 返回 200 时，清空 `.part` 重新下载；
- 换源时**保留** `.part`，因为所有来源对应同一文件，最终由 SHA-256 裁决；只有校验失败才删除 `.part`；
- 下载完成后先校验大小和 SHA-256，通过后才 rename 为正式缓存文件。

### 5.5 可续传记录

- 权威来源是 `cache/downloads/*.part` 这一组文件：文件存在即代表下载未完成；
- 应用启动时扫描该目录，把结果写入 `config/downloads.json`（`DownloadSnapshot`），供下载管理页展示「可续传」条目；
- `downloads.json` 是**派生快照**，每次启动重写，从不作为判断依据；磁盘上 `.part` 不存在时，对应记录立即消失；
- 记录内容：文件名、已下载字节、清单声明的总大小、runtime / version / variant、文件修改时间；
- 文件修改时间使用 RFC 3339 UTC（`updatedAt`），与 `state.json` 的 `installedAt` 一致；无法读取时为 `null`；快照 `schemaVersion` 为 2，旧快照在读取时视为空并在下一次刷新时重建；
- 文件名无法在清单中匹配时（版本已下架或上游改名），仍保留记录但 `total` 与 runtime 元数据为空；
- 下载管理页的**任务历史**另行持久化到 `config/download-history.json`（`DownloadHistory`，`schemaVersion: 1`）：保存任务 id、runtime、version、variant、进度、峰值速度、状态、来源 ID 与 URL、阶段文字，以及开始时间 `startedAt`、完成/失败时间 `finishedAt`、有效下载用时 `durationMs`；完成/失败/暂停状态、峰值、来源与时间在重启后保留，运行中任务在下一次启动时恢复为“已暂停（上次退出时未完成）”可继续；清空记录或删除单条任务会同步写回该文件。该文件与 `downloads.json` 职责分离：前者保存用户可见任务历史，后者继续作为 `.part` 的派生快照；
- 删除或清空任务时，DevHub 同步删除对应 `.part`（按 manifest artifact 文件名映射）；若文件仍被占用或尚未创建，将文件主干名写入 `config/pending-partial-cleanup.txt`，下次 `load_data`/启动前重试清理并在派生快照中过滤，避免已删除任务以「可续传」条目复现；

## 6. 版本收录策略

首期不追求“全部历史版本”，按以下规则维护：

1. 每个运行时收录最近 **3 个 minor** 的最新 patch；
2. 已 EOL 的 PHP 版本作为 `legacy` 额外收录，用于兼容与安全研究，不占“最近 3 个 minor”名额；
3. `legacy` 只收录 **x64 NTS** 构建；PHP 5.2–5.4 只有 x86 构建，且依赖 VC6/VC9，暂不收录；
4. 每个 minor 只收录最新 patch，不收录同一 minor 的中间 patch；
5. Java 8 按 8u 补丁收录最近 6 个版本（当前 8u514 / 8u512 / 8u504 / 8u502 / 8u492 / 8u482）；Java 11 / 17 / 21 / 25 各收录一个 LTS 版本，并补充当前/上一非 LTS 的 JDK 27 / 26；
6. Nginx 收录 mainline 最新（1.31.11）、stable 最新（1.30.9），以及 1.28.3 至 1.0.15 的 15 个最终 patch（标 `legacy`），共 17 个版本；官方只提供 `.asc` 签名，SHA-256 由下载后复算并与镜像逐字节比对；
7. MariaDB 收录当前 stable（12.3.4）与四条 LTS 线的最新 patch（11.8.10、11.4.14、10.11.20、10.6.28），共 5 个版本；SHA-256 从官方 REST API 获取并与镜像下载物比对；
8. PostgreSQL 收录 17.x 最新三个 patch（17.10、17.9、17.8）与 16/15 线最新 patch（16.11、15.15），共 5 个版本；只有 EDB 单源，SHA-256 为下载后复算；
9. Node.js 收录当前三条 LTS 线（26.15.0 / 24.24.0 / 22.24.0）以及 legacy LTS 最终版 20.20.2 / 18.20.8 / 16.20.2 / 14.21.3；官方源 + TUNA / 腾讯云 / 南京大学 / npmmirror（26 与 legacy 另有华为云；华为云无 24/22 文件），SHA-256 取自官方 `SHASUMS256.txt` 并与各镜像下载物比对；
10. LLVM MinGW 收录 6 个 release（20261202 / 20261117 / 20261104 / 20261020 / 20261006 / 20260602），UCRT x64；SHA-256 取 GitHub asset `digest` 字段（与用户实测值一致）；源顺序为 `gh-proxy.com` 代理（10）→ 官方 GitHub（20）→ 清华镜像（30，仅 20260602 存在该文件）；代理仅作传输通道，校验值一律取官方 digest，篡改会在校验阶段被拦截；不收 cmake、不收交叉前缀工具；
11. 预发布默认不展示，除非用户开启“显示预发布”；
12. 每个收录版本必须实际下载并校验 SHA-256；运行验证在 VM 中完成，需要对应 VC++ 运行库时由用户自行安装（DevHub 只读检测、不安装运行库）。

**PHP 收录范围**：

- stable：8.6.0、8.5.13、8.4.28；
- legacy：8.3.37、8.2.36、8.1.34、8.0.30、7.4.33、7.3.33、7.2.34、7.1.33、7.0.33、5.6.40、5.5.38。

**校验值来源**：

- 仍在官方 `releases.json` / `sha256sum.txt` 中的版本，直接使用官方 SHA-256；
- 7.0–7.3、5.5、5.6 的最终 patch 使用官方历史 `sha256sum.txt`（Internet Archive 快照）中的 SHA-256；
- 所有新增条目均已从 `windows.php.net` 实际下载并复算 SHA-256，与官方值一致；
- 不收录只有 SHA-1 或完全没有官方校验值的构建。若未来确需收录，必须先从官方 HTTPS 下载、用官方 SHA-1 交叉核对（如有），再 pin SHA-256，并在维护记录中注明来源与日期；不得关闭校验。

逐版本的来源和复算记录见 [php-legacy-checksums.md](../notes/php-legacy-checksums.md)。

**Python 收录范围**：

- stable：3.15.3、3.14.11、3.13.17、3.12.10、3.11.9（各 minor 最新且官方仍提供 Windows embeddable 二进制的版本；3.11+ 后续安全版本无 Windows 二进制）；
- legacy：3.10.11、3.9.13、3.8.10、3.7.9、3.6.8、3.5.4（各 minor 最后一个带 Windows embeddable 二进制的版本）与 2.7.18（官方 PSF NuGet 包 `python2`，`tools/` 布局）；
- 3.16.0 等预发布版本默认不收录；Python 2.7.18 无官方 embeddable zip，使用官方 NuGet 包，需用户自行安装 VC++ 2008 x64 运行库（MSVCR90.dll）；
- 新增 Python 版本已用 WSL 从 TUNA / BFSU / NJU / 华为云 / 阿里云 / NuGet 官方端点下载核对 `Content-Length` 与 SHA-256；华为云 3.12.10/3.11.9、阿里云 3.11+ 字节不一致未收录，腾讯云无 Python 目录、网易 404、搜狐 403 未收录；PyPI/pip/venv 不在范围。

**Go 收录范围**：

- stable：1.27.5、1.26.12；legacy：1.25.14、1.25.9、1.24.13、1.23.12、1.22.12、1.21.13、1.20.14（amd64）；
- 来源为官方 `go.dev/dl/` + 阿里云 + 南京大学镜像；SHA-256 与大小取自官方 `go.dev/dl/?mode=json&include=all`，已用 WSL 从南京大学镜像逐个下载并核对全部 9 个版本；保留已 VM 验证的 1.25.9，同时补充最新 1.25.14。

> 说明：PHP 5.2–5.4 等已 EOL 且不满足 x64 或校验值要求的版本默认不收录；如后续有明确需求，再单独评估。

示例（仅为格式示意，实际版本以上表为准）：

- PHP：8.6.x、8.5.x、8.4.x 各一个最新 patch，另加 legacy 最终 patch；
- Python：3.15.x / 3.14.x / 3.13.x / 3.12.x / 3.11.x 各一个，同时保留 3.10.x–3.5.x 最终 embeddable 与 Python 2.7.18；
- Go：1.27.5 / 1.26.12 stable，另含 1.25–1.20 legacy；Node.js：26/24/22 LTS 与 20/18/16/14 legacy；
- Java：8u514 / 8u512 / 8u504 / 8u502 / 8u492 / 8u482，11 / 17 / 21 / 25 LTS，以及 27 / 26。

## 7. 分发与信任

### 7.1 首期

- manifest 随应用打包，位于 `assets/manifests/manifest.json`；
- 应用启动时加载并校验；损坏则提示重新安装/更新应用；
- 不联网拉取 manifest，保证离线可用和可复现；
- UI 的“重新加载”只重新读取本地 manifest 和安装状态，不发起网络请求；
- 版本列表随 DevHub 版本更新；界面展示 `generatedAt`，便于判断清单新旧。

### 7.2 后续版本

- 支持远程 manifest + 本地缓存；
- 远程更新必须 HTTPS，校验 schema 后原子替换；
- 保留上一份可用 manifest，失败可回滚；
- 增加签名（如 Ed25519/minisign）后才考虑“自动信任远程清单”；
- 远程清单不得引入新的 `postInstall` 动作 ID，除非应用版本已支持。

## 8. 校验规则

加载 manifest 时必须检查：

- `schemaVersion` 受支持；
- 运行时 ID 在允许集合内；
- 版本号可解析，排序稳定；
- 同一版本内 `variant.id` 不重复；
- `arch` 首期只允许 `x64`；
- `sha256` 为 64 个字符的小写十六进制；
- `size > 0`；
- `sources` 非空，URL 为 HTTPS（测试 fixture 除外），`priority` 不重复或可稳定排序；
- `stripPrefix` 不含 `..`、盘符、绝对路径；
- `postInstall` 的动作 ID 已注册；
- 不允许多个版本条目重复同一 `(version, variant.id)`。

校验失败时：

- 不进入安装流程；
- 错误分类为 `ManifestInvalid`；
- 日志记录具体字段路径，便于维护者修复。

## 9. 兼容性与演进

- `schemaVersion` 只在破坏性变更时递增；
- 新增可选字段不递增版本；
- 删除/重命名字段必须递增，并提供迁移说明；
- 应用遇到高于自身支持的 `schemaVersion` 时拒绝加载，提示更新应用；
- manifest 更新由维护者评审，必须附带来源验证记录（下载成功、校验值、运行验证）。

## 10. 待确认

- D-03 Python 发行方式（3.x 采用官方 embeddable 3.5.4–3.15.3，2.7.18 采用官方 NuGet 包；pip/venv 不在范围；PBS 等第三方构建暂不采用）；
- D-04 PHP 国内镜像是否存在（影响 `sources` 数量）；
- D-06 版本收录的 minor 数量是否按 3 个执行（legacy 版本单独维护）；
- 是否需要为每个来源记录 `verifiedAt`（首期可先不加，M1 视维护成本决定）。

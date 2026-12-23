# 清单维护与下载

[manifest.json](../../assets/manifests/manifest.json) 由 [manifest.rs](../../crates/newenv-core/src/manifest.rs) 在编译时嵌入。修改清单后要重新构建，刷新页面无法加载磁盘上的新清单。

## 新增一个版本

1. 找到同系列条目，核对版本、变体、架构和压缩包内部目录。保留完整版本号，包括 MySQL 的第四段和 Java 的构建后缀。
2. 从可信来源核对文件大小与 SHA-256。多个来源必须返回相同字节。记录校验依据，示例见 [PHP](../notes/php-legacy-checksums.md)、[MariaDB](../notes/mariadb-checksums.md)、[PostgreSQL](../notes/postgresql-checksums.md)、[Nginx](../notes/nginx-checksums.md) 和 [Node.js](../notes/nodejs-checksums.md)。
3. 核对 `stripPrefix`、命令路径和 `postInstall`。布局有变化时检查[适配器](runtime-adapters.md)。
4. 在 VM 验证安装、启用、切换、卸载。有本地运行层时单独验证启动和数据保留。

## Schema v1

### 顶层结构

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

### 版本与变体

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

### 字段说明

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
| `variant.flavor` | string | 是 | 运行时自定义：PHP `nts`/`ts`；Python 发行方式；Go `default`；Java `jdk`；Maven `apache`；Composer `phar` |
| `variant.displayName` | string | 是 | 界面显示名 |
| `artifact.archive` | string | 是 | `zip`、`tar.gz` 或 `file`（单文件直接复制，如 Composer phar） |
| `artifact.stripPrefix` | string | 否 | 解压时去掉的顶层目录，如 `go/`；空表示无；`file` 归档不使用 |
| `artifact.fileName` | string | 否 | 下载缓存文件名覆盖值，避免多个版本共用同名 URL（如 Composer 各版本 `composer-<version>.phar`） |
| `artifact.target` | string | 否 | `file` 归档的目标文件名，如 `composer.phar`；必须为单级安全文件名 |
| `artifact.size` | int | 是 | 压缩包或单文件字节数 |
| `artifact.sha256` | string | 是 | 64 个字符的小写十六进制 |
| `artifact.sources` | array | 是 | 至少一个来源 |
| `source.id` | string | 是 | 来源标识，如 `official`、`mirror-cn` |
| `source.url` | string | 是 | HTTPS URL |
| `source.priority` | int | 是 | 数字越小越优先 |
| `source.region` | string | 否 | `global` / `cn`，用于展示和筛选 |
| `artifact.postInstall` | array | 否 | 内置动作 ID 列表，未知 ID 视为清单错误 |

> 说明：JSON 字段使用 camelCase；Rust 内部模型使用 snake_case，序列化时做映射。首期一个变体只对应一个 artifact；字段仍用单对象，避免过度设计。后续如需多 artifact（如不同压缩格式），再升级 schema。

## 版本与变体规则

### 版本号

- 使用点分数字：`8.3.14`、`3.12.8`、`1.23.4`；
- Java 8 使用 `8u514-b01` 形式；排序需把 `u`、`_`、`-` 视为分隔符，并保持 `8u514 > 8u512 > 8u504`；
- 允许后缀（预发布）：`3.13.0rc1`、`1.24beta1`，但 `channel` 必须标为 `prerelease`；
- 排序按数字段比较，预发布低于同版本正式版；
- 展示与目录名使用规范化后的字符串。

### 变体

| 运行时 | 变体维度 | 说明 |
|---|---|---|
| PHP | `flavor`: `nts` / `ts`；`arch`: x64 | 默认 NTS x64；TS 作为可选变体 |
| Python | `flavor`: 发行方式（`nuget` / `standalone`）；`arch`: x64 | Python 3 仅保留 3.11–3.15 的 `standalone-x64`（tar.gz，`install_only_stripped`）；2.7.18 保留 legacy `nuget-x64` |
| Maven | `flavor`: `apache`；`arch`: x64 | `windows-x64`；Apache Maven 3.10.3 / 3.9.16 / 3.9.15 / 3.9.13 / 3.8.8；`zip`，`stripPrefix: apache-maven-<version>/` |
| Composer | `flavor`: `phar`；`arch`: x64 | `phar`；单个 `composer.phar`（`archive: "file"`、`target: "composer.phar"`、`fileName: "composer-<version>.phar"`），10 个版本含 legacy 2.2.9 |
| Go | `arch`: x64 | 默认 amd64；ARM64 后续 |
| Java | `flavor`: `jdk`；`arch`: x64 | `temurin-x64`；JDK 8 / 11 / 17 / 21 / 25 / 26 / 27 |
| Nginx | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| MariaDB | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| PostgreSQL | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| Node.js | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| MySQL | `flavor`: `windows`；`arch`: x64 | `windows-x64` |
| LLVM MinGW | `flavor`: `windows`；`arch`: x64；UCRT 运行时 | `windows-x64` |

同一 `(runtime, version)` 下 `variant.id` 必须唯一。安装目录名使用 `version-variant`。

## 来源选择、回退与续传

### 默认顺序

- 同一 artifact 的多个来源在安装前**并行探测**：各发一个 `Range: bytes=0-524287` 请求，读到 512 KB 或 1.5 秒即停，最多等 4 秒；
- 按实测吞吐从高到低排序；吞吐相同则 `priority` 小的优先；
- 探测失败的来源排在最后，仍作为兜底尝试，不直接丢弃；
- 单来源直接使用。多来源的测速和排序实现见 [source.rs](../../crates/newenv-core/src/source.rs)。

### 回退判定

以下情况切换到下一来源：

- DNS/连接失败、TLS 失败；
- 连接超时或请求超时；
- HTTP 404/403/5xx；
- 下载完成但大小不符或 SHA-256 不符。

### 超时与重试

- 探测：连接 3 秒、整体 4 秒；
- 下载：连接 10 秒、单次请求整体 120 秒；超时后保留 `.part`，下一次尝试从已有字节续传；
- 每个来源最多 2 次尝试（网络类错误），重试从 `.part` 已有字节继续；
- 续传时校验 `Content-Range` 的起始偏移和总大小；服务器返回的偏移或总大小与 manifest 不符时丢弃 `.part` 重新下载；
- 整包下载时用 `Content-Length` 与 manifest 大小比对，不一致直接换源，不把错误文件读完；
- 所有来源失败后，返回汇总错误，包含每个来源的失败原因。

### 断点续传

- `.part` 文件固定在 `cache/downloads/<file_name>.part`；
- 有 `.part` 时用 `Range: bytes=<len>-` 续传；
- 服务器忽略 Range 返回 200 时，清空 `.part` 重新下载；
- 换源时**保留** `.part`，因为所有来源对应同一文件，最终由 SHA-256 裁决；只有校验失败才删除 `.part`；
- 下载完成后先校验大小和 SHA-256，通过后才 rename 为正式缓存文件。

### 可续传记录

- 权威来源是 `cache/downloads/*.part` 这一组文件：文件存在即代表下载未完成；
- 应用启动时扫描该目录，把结果写入 `config/downloads.json`（`DownloadSnapshot`），供下载管理页展示「可续传」条目；
- `downloads.json` 是**派生快照**，每次启动重写，从不作为判断依据；磁盘上 `.part` 不存在时，对应记录立即消失；
- 记录内容：文件名、已下载字节、清单声明的总大小、runtime / version / variant、文件修改时间；
- 文件修改时间使用 RFC 3339 UTC（`updatedAt`），与 `state.json` 的 `installedAt` 一致；无法读取时为 `null`；快照 `schemaVersion` 为 2，旧快照在读取时视为空并在下一次刷新时重建；
- 文件名无法在清单中匹配时（版本已下架或上游改名），仍保留记录但 `total` 与 runtime 元数据为空；
- 下载管理页的**任务历史**另行持久化到 `config/download-history.json`（`DownloadHistory`，`schemaVersion: 1`）：保存任务 id、runtime、version、variant、进度、峰值速度、状态、来源 ID 与 URL、阶段文字，以及开始时间 `startedAt`、完成/失败时间 `finishedAt`、有效下载用时 `durationMs`；完成/失败/暂停状态、峰值、来源与时间在重启后保留，运行中任务在下一次启动时恢复为“已暂停（上次退出时未完成）”可继续；清空记录或删除单条任务会同步写回该文件。该文件与 `downloads.json` 职责分离：前者保存用户可见任务历史，后者继续作为 `.part` 的派生快照；
- 删除或清空任务时，NewEnv 同步删除对应 `.part`（按 manifest artifact 文件名映射）；若文件仍被占用或尚未创建，将文件主干名写入 `config/pending-partial-cleanup.txt`，下次 `load_data`/启动前重试清理并在派生快照中过滤，避免已删除任务以「可续传」条目复现；

## 清单评审

以下是评审清单。解析器当前执行的校验见 [manifest.rs](../../crates/newenv-core/src/manifest.rs)。

- `schemaVersion` 受支持；
- 运行时 ID 在允许集合内；
- 版本号可解析，排序稳定；
- 同一版本内 `variant.id` 不重复；
- `arch` 首期只允许 `x64`；
- `sha256` 为 64 个字符的小写十六进制；
- `size > 0`；
- `sources` 非空，URL 为 HTTPS（测试 fixture 除外），`priority` 不重复或可稳定排序；
- `stripPrefix` 不含 `..`、盘符、绝对路径；
- `fileName` / `target` 只允许安全文件名；`archive: "file"` 必须提供 `target` 或可用的 `fileName`；
- `postInstall` 的动作 ID 已注册；
- 不允许多个版本条目重复同一 `(version, variant.id)`。

## 格式演进

- `schemaVersion` 只在破坏性变更时递增；
- 新增可选字段不递增版本；
- 删除/重命名字段必须递增，并提供迁移说明；
- 应用遇到高于自身支持的 `schemaVersion` 时拒绝加载，提示更新应用；
- manifest 更新由维护者评审，必须附带来源验证记录（下载成功、校验值、运行验证）。

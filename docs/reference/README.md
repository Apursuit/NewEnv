# 本地参考资料

> 状态：草案（待评审）｜最后更新：2026-12-11
>
> 本文说明如何把 GPUI / GPUI Kit 文档拉到本地，供开发时查阅。实际下载的文档放在仓库根目录的 `.ref/`，**已被 `.gitignore` 忽略，不进入提交**。

## 1. 为什么放本地

- 开发机访问部分文档站不稳定，在线查文档会打断编码；
- 里程碑内版本锁定，固定版本的文档比“最新文档”更可靠；
- 本地 Markdown 可以直接被编辑器和 AI 工具检索，不依赖网络；
- 文档体积可控，且不污染仓库历史。

## 2. 当前固定版本

| 项目 | 版本 | 来源 | 本地目录 |
|---|---|---|---|
| GPUI 官方指南 | `v0.3.0` tag | `zed-industries/gpui` 的 `docs/` | `.ref/gpui-0.3.0/` |
| GPUI Kit 文档 | `v0.13.0` tag | `longbridge/gpui-kit` 的 `website/` 与 `docs/` | `.ref/gpui-kit-0.13.0/` |

注意：

- 项目锁定 `gpui-kit = "=0.13.0"`；该版本依赖的上游 GPUI 快照是 **`gpui-pre 0.3.16`**（见 GPUI Kit v0.13.0 的 `Cargo.toml`）。
- `gpui-pre 0.3.16` 是 Zed 仓库 `zed@344bcda` 的快照，发布于 2026-12-07；GPUI 仓库当前只有 `v0.3.0` tag，**没有 `v0.3.16` tag**。
- 不要用 GPUI 仓库的 `main` 代替实际依赖：`main` 的 workspace 版本是 0.3.0，不等于 `gpui-pre 0.3.16`。
- GPUI 官方指南来自 `v0.3.0` tag，与 `gpui-pre 0.3.16` 可能存在 API 差异。涉及具体 API 时，以本机 `cargo doc` 生成的 `gpui-pre 0.3.16` 文档或 `https://docs.rs/gpui-pre/0.3.16/` 为准。
- GPUI Kit 文档目录同时包含英文与 `zh-CN` 中文页面；中文页面适合快速阅读，英文页面通常更新更完整。

## 3. 目录示例

```text
DevHub/
├── .ref/                              # 本地参考，不提交
│   ├── gpui-0.3.0/
│   │   └── docs/
│   │       ├── README.md
│   │       └── src/
│   │           ├── SUMMARY.md
│   │           ├── quick-start.md
│   │           ├── concepts/
│   │           └── ...
│   └── gpui-kit-0.13.0/
│       ├── README.md
│       ├── Cargo.toml
│       ├── crates/
│       │   └── kit/
│       │       └── Cargo.toml
│       ├── docs/
│       └── website/
│           ├── docs/
│           ├── component/
│           ├── base/
│           └── zh-CN/
└── docs/reference/README.md           # 本文件，提交
```

## 4. 重新拉取

当前开发机访问 GitHub 不稳定时，使用 `gh-proxy.com` 前缀加速：

```powershell
# GPUI 官方指南（示例：单页）
curl.exe -sSL --max-time 90 `
  -o .ref/gpui-0.3.0/docs/src/quick-start.md `
  "https://gh-proxy.com/https://raw.githubusercontent.com/zed-industries/gpui/v0.3.0/docs/src/quick-start.md"

# GPUI Kit README（示例：单页）
curl.exe -sSL --max-time 90 `
  -o .ref/gpui-kit-0.13.0/README.md `
  "https://gh-proxy.com/https://raw.githubusercontent.com/longbridge/gpui-kit/v0.13.0/README.md"
```

完整批量下载脚本不属于产品代码，可按需在临时目录生成；仓库只保留本说明。拉取后应检查：

- 文件不是 404 页面或 HTML 错误页；
- `GPUI Kit/Cargo.toml` 与 `GPUI Kit/crates/kit/Cargo.toml` 中 `gpui = { package = "gpui-pre", version = "=0.3.16" }` 与项目锁定版本一致；
- GPUI 参考文档的 tag 和实际依赖快照的差异已记录在上文；
- 文档日期与当前里程碑一致。

## 5. 许可与边界

- GPUI：Apache-2.0；
- GPUI Kit：代码示例 Apache-2.0；文档正文与插图 CC BY 4.0，使用时需保留署名、来源链接和许可说明；
- `.ref/` 只用于本地开发参考，不随 DevHub 发布，不再分发；
- 不要把 `.ref/` 加入提交，也不要把其中的大段内容复制进产品文档而不带署名。

## 6. 与项目文档的关系

- 项目自身的架构与决策以 [docs/00-index.md](../00-index.md) 为准；
- 项目结构规划见 [docs/02-architecture/project-structure.md](../02-architecture/project-structure.md)；
- GPUI/GPUI Kit 的上游文档只作为实现参考，不改变本项目的范围与约束。

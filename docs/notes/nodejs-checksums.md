# Node.js 版本校验记录

> 核对日期：2026-12-16
> 来源：`nodejs.org/dist` 官方 zip，按官方 `SHASUMS256.txt` 校验；并在 WSL 中逐个下载 TUNA、腾讯云、南京大学、npmmirror 镜像（华为云仅 26.15.0 与 legacy 版本存在）复算 SHA-256，确认逐字节一致。

## 收录范围

- LTS：
  - 26 线：26.15.0（Lithium LTS）
  - 24 线：24.24.0（Krypton LTS）
  - 22 线：22.24.0（Jod LTS）
- legacy（EOL LTS 最终版，安装时提示 legacy/EOL）：
  - 20 线：20.20.2（Iron LTS）
  - 18 线：18.20.8（Hydrogen LTS）
  - 16 线：16.20.2（Gallium LTS）
  - 14 线：14.21.3（Fermium LTS）
- 只收录 Windows x64 zip，v27 仍为 alpha，不收录。

## 校验值

| 版本 | 文件 | 大小（字节） | SHA-256 |
|---|---|---:|---|
| 26.15.0 | `node-v26.15.0-win-x64.zip` | 41178511 | `879421a4c4fc4c77a55c8e12ac1e1dadb3c4d4a52292d89d86a853468ba97f53` |
| 24.24.0 | `node-v24.24.0-win-x64.zip` | 37858374 | `97cde0e6f2bfc44422cdb37ea507ca06f257b8bd70852ee532d44684e46561fc` |
| 22.24.0 | `node-v22.24.0-win-x64.zip` | 35732120 | `4263b6f719b291ceec663d4416100e745429f3981e76eb97d362409e635e3366` |
| 20.20.2 | `node-v20.20.2-win-x64.zip` | 30283903 | `dc3700fdd57a63eedb8fd7e3c7baaa32e6a740a1b904167ff4204bc68ed8bf77` |
| 18.20.8 | `node-v18.20.8-win-x64.zip` | 28782590 | `1a1e40260a6facba83636e4cd0ba01eb5bd1386896824b36645afba44857384a` |
| 16.20.2 | `node-v16.20.2-win-x64.zip` | 26923830 | `f8bb35f6c08dc7bf14ac753509c06ed1a7ebf5b390cd3fbdc8f8c1aedd020ec3` |
| 14.21.3 | `node-v14.21.3-win-x64.zip` | 29088388 | `47cfb919bb86ab681369636a9cb925e2bd61991aad1638b2e38e61ec956796a6` |

## 镜像来源

| 来源 ID | 地址 | 核对结果 |
|---|---|---|
| `official` | `https://nodejs.org/dist/` | 提供官方 `SHASUMS256.txt` |
| `tuna` | `https://mirrors.tuna.tsinghua.edu.cn/nodejs-release/` | 全部 7 个版本逐字节一致 |
| `tencent` | `https://mirrors.cloud.tencent.com/nodejs-release/` | 全部 7 个版本逐字节一致 |
| `nju` | `https://mirror.nju.edu.cn/nodejs-release/` | 全部 7 个版本逐字节一致 |
| `npmmirror` | `https://cdn.npmmirror.com/binaries/node/` | 全部 7 个版本逐字节一致 |
| `huaweicloud` | `https://mirrors.huaweicloud.com/nodejs/` | 26.15.0 与 20/18/16/14 一致；24.24.0 / 22.24.0 无文件 |

阿里云 `mirrors.aliyun.com/nodejs-release/` 存在但本次下载持续超时，未完成全量核对，暂未加入；USTC 本次验证环境返回 403。

## 结构说明

各版本 `node.exe` 位于压缩包顶层目录；`node_modules\npm\bin\npm-cli.js` 与 `npx-cli.js` 路径一致。shim 仍为 `node`、`npm`、`npx` 三个，不 shim `corepack`。

- Node 26 已移除 corepack；
- Node 24 / 22 / 20 / 18 / 16 / 14 是否自带 corepack 不影响 DevHub（不创建 corepack shim）；
- 不生成 `.cmd`，`npm`/`npx` 由同目录 `node.exe` 执行 JS 入口。

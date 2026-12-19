# PHP 版本校验记录

> 核对日期：2026-12-12
> 方法：从 `windows.php.net` 下载对应 zip，复算 SHA-256，与官方校验文件比对；大小与 `Content-Length` 一致。
> 覆盖本次新增和复核的条目；8.4.28 / 8.5.13 已在既有 manifest 中，未重复列出。
> 2026-12-19 说明：PHP 在 2026-12-17 发布 8.6.1 / 8.5.14 / 8.4.29 后，8.6.0 / 8.5.13 / 8.4.28 已从 releases 目录移入 `https://downloads.php.net/~windows/releases/archives/`；manifest 中这些版本及全部 legacy 版本改用 `downloads.php.net` 的 archives 直链，文件大小与 SHA-256 不变。

## 收录范围

只收录 x64 NTS 构建。PHP 5.2–5.4 没有 x64 构建，且依赖 VC6/VC9，暂不收录。

## 校验值来源

| 版本 | 文件 | 大小（字节） | SHA-256 | 校验值来源 |
|---|---|---:|---|---|
| 5.5.38 | `php-5.5.38-nts-Win32-VC11-x64.zip` | 21081117 | `abdf2fefcd7d1daf75d689e309e8571879b15d4b61726546e4e064f96167387a` | 官方 `sha256sum.txt` 的 2017-09-14 快照 |
| 5.6.40 | `php-5.6.40-nts-Win32-VC11-x64.zip` | 23032238 | `3d7668280fa4b16f70705539ba1e4ea17eef344c81e82881cbeca26fb7f181f1` | 官方 `sha256sum.txt` 的 2019-06-01 快照 |
| 7.0.33 | `php-7.0.33-nts-Win32-VC14-x64.zip` | 24425705 | `bba39bde5b0bd50efadc11e2716c7528669945f9d1397d707486e401e67e89fb` | 官方 `sha256sum.txt` 的 2019-06-01 快照 |
| 7.1.33 | `php-7.1.33-nts-Win32-VC14-x64.zip` | 24268222 | `071438be5bbaee8b34894ddba7852b6040991a3c853ab8141efcb1b6655bbbef` | 官方 `sha256sum.txt` 的 2020-06-01 快照 |
| 7.2.34 | `php-7.2.34-nts-Win32-VC15-x64.zip` | 26121534 | `3c673eab656e26fd6bc3ad27fe71169ad888b04e21d63d3c6b3151d5ed216563` | 官方 `sha256sum.txt` 的 2021-01-01 快照 |
| 7.3.33 | `php-7.3.33-nts-Win32-VC15-x64.zip` | 25625477 | `5eaf3cad80e678623f222a42c99bcefcc60eea359d407fb51e805afdb3b13e5e` | 官方 `releases.json` 的 2022-01-15 快照 |
| 7.4.33 | `php-7.4.33-nts-Win32-vc15-x64.zip` | 26132214 | `14ae3250d4447c8ccfc4c45a70d90adfbcd61e728d85f0be56a7ddf8f9c8aace` | 官方 `releases.json`（2026-12-12 获取） |
| 8.0.30 | `php-8.0.30-nts-Win32-vs16-x64.zip` | 26766957 | `dfb70498ffa2c617f2f655a155564697e3c9cca41709938fd1a5997d1d5b0785` | 官方 `releases.json`（2026-12-12 获取） |
| 8.1.34 | `php-8.1.34-nts-Win32-vs16-x64.zip` | 30822368 | `9cfe246cb144076c16f5913a3ef88a474c3dd7e60f0f0c8bb95faf68674016cc` | 官方 `releases.json`（2026-12-12 获取） |
| 8.2.36 | `php-8.2.36-nts-Win32-vs16-x64.zip` | 33785611 | `0b541b7e9db3c55b9324f3f1f30f084a340657d1b57ca4f7a3acaca6b2e8a799` | 官方 `releases.json`（2026-12-12 获取） |
| 8.3.37 | `php-8.3.37-nts-Win32-vs16-x64.zip` | 34185054 | `38808a798485e1c0938dfcce7e942131415fc6c7834f83a5a85a4c4edb5539d6` | 官方 `releases.json`（2026-12-12 获取） |
| 8.6.0 | `php-8.6.0-nts-Win32-vs18-x64.zip` | 39660643 | `d4783fffe1f4ab072600daff1622a7a2df936957a787a338c59e3dbd4d846d98` | 官方 `releases.json`（2026-12-12 获取） |

## 结论

- 上述条目全部有官方 SHA-256，没有使用“首次下载后 pin”的弱信任模式。
- 运行验证在 VM 中完成。5.5/5.6 需要 VC++ 2012 x64，7.0/7.1 需要 VC++ 2015 x64；DevHub 不检查、不安装运行库。
- 如未来需要收录没有官方 SHA-256 的构建，必须先取得官方 SHA-1 或独立校验值，再 pin SHA-256，并在此文件记录来源与日期；不得关闭校验。

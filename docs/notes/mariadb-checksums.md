# MariaDB 版本校验记录

> 核对日期：2026-12-12
> 方法：SHA-256 取自 MariaDB 官方 REST API，再从阿里云镜像下载对应 zip 复算并比对。
> 官方 archive 国内直连很慢，实际下载走阿里云镜像。

## 收录范围

- stable：12.3.4；
- LTS：11.8.10、11.4.14、10.11.20、10.6.28；
- 仅收录 Windows x64 官方构建（`winx64-packages`）。

## 校验值

| 版本 | 通道 | 文件 | 大小（字节） | SHA-256 | 镜像一致性 |
|---|---|---|---:|---|---|
| 12.3.4 | stable | `mariadb-12.3.4-winx64.zip` | 106623921 | `178020ae8ff7d0caf77b5a3ad7e33e574e13001352d31b02503f97224e4b1f77` | 阿里云一致 |
| 11.8.10 | lts | `mariadb-11.8.10-winx64.zip` | 99027722 | `05d04b46763ea3dc9111bfc82dc061e0a158c682a73d31ba34b13f2653c88d17` | 阿里云一致 |
| 11.4.14 | lts | `mariadb-11.4.14-winx64.zip` | 97165882 | `9d9b410eb7b65f6616f29d933d76ee90cf7af4ba179a2d437e0f09f5bf6650df` | 阿里云一致 |
| 10.11.20 | lts | `mariadb-10.11.20-winx64.zip` | 94138206 | `aad30008fd9ce30c12366edc6414920d8596e69d7db94de50c63642a6e2982c3` | 阿里云一致 |
| 10.6.28 | lts | `mariadb-10.6.28-winx64.zip` | 87852101 | `a4e5cd01587d1662728f0cf0d8bb3d1aaedc6861b272cec18f504ab4ba8b2f72` | 阿里云一致 |

## 结论

- 阿里云镜像 5 个版本与官方 REST API 校验值逐字节一致，可作回退源；
- 清华、USTC 返回 200 但未逐一复算，暂未收录；华为云未镜像该包；
- 包内自带 VC++ 2015-2022 运行库（`vcruntime140` 等），smoke check 不依赖系统预装；
- 如未来收录新版本，必须从官方 REST API 取 SHA-256，并与镜像下载物比对后再写入 manifest。

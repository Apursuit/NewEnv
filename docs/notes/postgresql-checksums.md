# PostgreSQL 版本校验记录

> 核对日期：2026-12-12
> 方法：从 `get.enterprisedb.com` 下载对应 zip，复算 SHA-256 并做 zip 完整性校验。
> EDB 不提供 `.sha256` 文件，且没有可用镜像可交叉比对，因此 SHA-256 为单次复算值。

## 收录范围

- 17 线：17.10、17.9、17.8；
- 16 线：16.11；
- 15 线：15.15；
- 仅收录 Windows x64 binaries（`-1-windows-x64-binaries.zip`）。
- 14 线已于 2026-11 结束支持，不收录。

## 校验值

| 版本 | 文件 | 大小（字节） | SHA-256 |
|---|---|---:|---|
| 17.10 | `postgresql-17.10-1-windows-x64-binaries.zip` | 333925750 | `f9aafca58e7026a1ef2caeee711acf761671e57904d430adc85f468374f5a821` |
| 17.9 | `postgresql-17.9-1-windows-x64-binaries.zip` | 334313473 | `e4b31879202d87894375eee6cfc88adf5afbb030687a3674361d78e427357f24` |
| 17.8 | `postgresql-17.8-1-windows-x64-binaries.zip` | 334282538 | `46e7e920318fec3b37bb8490f249c5639bf18f4963b2938010588b81cc5ef03a` |
| 16.11 | `postgresql-16.11-1-windows-x64-binaries.zip` | 324093756 | `3761aee1252a2083679020b5dc79c75df2d567eea708a2cbb9f6ff5402e27101` |
| 15.15 | `postgresql-15.15-1-windows-x64-binaries.zip` | 322018785 | `41cdc0dc80c7e803525ec9b0dccd2dd7319231d7ff73137cf09662a6e50e977f` |

## 结论

- 五个包均通过 `unzip -tq` 完整性校验；
- 没有国内镜像，EDB 是唯一来源；下载中断后靠 Range 续传，不会自动换源；
- 包内不自带 VC++ 运行库，smoke check 依赖系统 `VCRUNTIME140`；
- 如未来收录新版本，必须从 EDB 官方下载、复算 SHA-256、通过 zip 完整性校验后再写入 manifest。

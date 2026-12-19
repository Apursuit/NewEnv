# ADR-0005：安装根目录由用户选择，默认 `%LOCALAPPDATA%\DevHub`

- 状态：已被 [ADR-0006](0006-installer-single-directory.md) 取代（2026-12-19）；以下为历史记录
- 日期：2026-12-11
- 决策者：项目所有者
- 相关文档：[架构总览](../02-architecture/overview.md)、[首期范围](../01-product/scope.md)、[交互流程](../03-ux/flows.md)

## 背景

DevHub 需要把运行时、下载缓存、状态和日志放在同一个根目录下。早期 README 设想使用 `~/devhub/bin`；后来考虑过固定 `%LOCALAPPDATA%\DevHub`。两种做法都不能同时满足“用户可控制位置”和“无需管理员权限”。

项目所有者决定：**安装根目录交给用户自行选择**，但仍需要一个稳定的默认值和一套校验规则，避免用户选到不可写、受保护或安装后会失效的位置。

候选位置：

| 方案 | 路径 | 特点 |
|---|---|---|
| A | `%LOCALAPPDATA%\DevHub` | 每用户、无漫游、符合 Windows 本地应用惯例、默认隐藏 |
| B | `%USERPROFILE%\devhub` | 显眼、易找；会出现在用户主目录 |
| C | `%APPDATA%\DevHub` | 会随企业漫游同步，体积大，不合适 |
| D | `C:\DevHub` | 需要根目录写权限，可能触发 UAC |
| E | 用户自定义 | 灵活，但需要路径校验和明确的“首期不迁移”边界 |

## 决策

首期在**首次启动或 `devhub init`** 时让用户选择安装根目录：

- 默认预填 `%LOCALAPPDATA%\DevHub`；
- 用户可以改为其他本地固定磁盘上的绝对路径；
- 选择结果写入固定位置的 `bootstrap.json`；
- 之后启动自动使用该根目录，不再重复询问；
- 设置页展示实际路径并提供“打开目录”；
- 首期不支持安装后迁移根目录；更换根目录需要重新选择并重新安装。

### 固定指针

无论用户选择哪个安装根目录，指针文件都固定在：

```text
%LOCALAPPDATA%\DevHub\bootstrap.json
```

内容至少包含：

```json
{
  "schemaVersion": 1,
  "installRoot": "D:\\DevHub"
}
```

- `bootstrap.json` 很小，只保存指针和少量启动信息；
- 它不属于运行时安装内容，清理版本/缓存时不能删除；
- app 和 CLI 先读它；shim 不读它，shim 从自身路径推导根目录；
- 指针缺失或损坏时，提示用户重新选择/定位根目录，不静默回退到默认路径。

### 目录结构

```text
<install_root>\
├── bin\                          # shim + devhub.exe，PATH 唯一注入点
├── versions\                     # 运行时版本
├── cache\                        # 下载缓存、临时目录
├── config\
│   ├── state.json                # 安装记录 + active + commands
│   └── .lock                     # 单实例锁
└── logs\
```

默认情况下 `<install_root>` 就是 `%LOCALAPPDATA%\DevHub`，此时 `bootstrap.json` 与 `bin`、`versions` 等同级；用户选择其他目录时，`%LOCALAPPDATA%\DevHub` 下只保留 `bootstrap.json`。

### 路径校验

用户选择后、创建目录前必须校验：

1. 是绝对路径，带盘符；
2. 位于本地固定磁盘，不是 UNC/网络路径、可移动盘、光盘或未就绪盘符；
3. 不是盘符根（如 `D:\`）；
4. 不在 `%ProgramFiles%`、`%ProgramFiles(x86)%`、`%SystemRoot%`、`%SystemRoot%\System32` 等受保护位置；
5. 当前用户可创建目录并写入文件；
6. 剩余空间满足当前安装的最低要求；
7. 路径长度可控：建议不超过 80 个字符；超过 120 个字符时提示风险并要求用户确认；
8. 目录不存在时创建；已存在且非空时：
   - 如果存在 DevHub 的 `config/state.json`，提示“使用已有安装”；
   - 如果包含 `bin`、`versions`、`cache`、`config`、`logs` 等 DevHub 保留的同名项，拒绝使用，并提示选择空目录或在其下新建子目录；
   - 其他情况必须确认“使用此目录”，且不得覆盖/删除已有文件。

### 与 PATH 的关系

- PATH 只注入 `<install_root>\bin`；
- 是否加入 PATH 由用户单独选择（D-02），与根目录选择解耦；
- 加入时前置到用户 PATH；移除时只删除 DevHub 添加的条目，不覆盖用户之后新增的其他条目；
- 修改后广播环境变量变更；
- 用户跳过 PATH 时，仍可安装和使用；通过 `<install_root>\bin\devhub.exe` 的完整路径调用，或手动加入 PATH；
- 只改用户 PATH；系统 PATH 中已有同名程序时由 `doctor` 提示，不承诺 shim 优先；
- 不修改系统 PATH，不要求管理员权限。

## 后果

**正面**

- 用户可以把运行时放到空间充足的磁盘；
- 默认值仍然符合 per-user 应用的 Windows 惯例；
- 安装根目录与固定指针解耦，自定义目录后仍能自动恢复；
- PATH 注入点始终只有一个，切换版本零污染；
- 无管理员权限即可完成。

**负面**

- 首启多一步选择，用户可能选到不合适的位置，需要校验和提示；
- 首期不支持迁移，用户后期换盘需要重装；
- `bootstrap.json` 固定在 `%LOCALAPPDATA%`，如果该位置被清理，需要重新定位根目录；
- 自定义根目录可能影响备份软件的行为，需要文档说明；
- 路径过长、网络盘、可移动盘等边界需要测试覆盖。

## 备选方案

1. **固定 `%LOCALAPPDATA%\DevHub`**：实现最简单，但不满足“用户自行选择”，否决。
2. **固定 `%USERPROFILE%\devhub`**：可见性好，但仍不可选，且污染主目录，否决。
3. **`%APPDATA%`**：漫游同步不适合大量二进制文件，否决。
4. **`C:\DevHub` 作为默认**：可能需要提权，否决。
5. **把指针写注册表**：违背“配置不写注册表”的原则，否决。
6. **把指针放进安装根目录**：用户换目录后无法找到新位置，否决。

## 验证方式

- 默认路径和自定义路径各完成一次安装/切换/卸载；
- 自定义路径下 `bootstrap.json` 指向正确，重启后仍使用该路径；
- shim 从 `<install_root>\bin` 正确推导根目录，不依赖 `%LOCALAPPDATA%`；
- 受保护目录、盘符根、网络盘、可移动盘、只读目录被拒绝，且不产生半安装；
- 已存在且非空的目录不会被覆盖；含保留同名项时被拒绝；
- `bootstrap.json` 缺失/损坏时提示重新选择/定位，不崩溃；
- 跳过 PATH 时安装仍成功，可通过 `<install_root>\bin\devhub.exe` 完整路径使用；
- 移除 PATH 时只删除 DevHub 条目，保留用户后续新增条目；
- 全流程不触发 UAC。

## 决策状态

D-01 已确认。若后续要支持“安装后迁移根目录”，需要新增 ADR，并同步更新：

- 本 ADR；
- [架构总览](../02-architecture/overview.md) 的目录布局；
- [交互流程](../03-ux/flows.md) 的首启/设置流程；
- [测试矩阵](../04-quality/test-matrix.md) 的安装根目录用例；
- [项目结构](../02-architecture/project-structure.md) 的 `bootstrap.json` 说明。

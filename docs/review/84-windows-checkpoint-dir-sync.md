# 84 · Windows 检查点目录同步复核

日期：2027-01-01 · 版本：`0.3.39` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[80 · Windows 检查点目录同步](../80-windows-checkpoint-dir-sync.md)、[OPEN-ITEMS · FS-01](../OPEN-ITEMS.md)。

## 一、范围

`src/edit.rs` 的 `sync_dir`（unix / windows / 其它三 cfg 分支并返回 `bool`；Windows 分支 `FILE_FLAG_BACKUP_SEMANTICS` + `sync_all`）与单测 `sync_dir_flushes_and_reports_failures`；版本 `0.3.39`。`Plan::apply` / `Plan::save` 的发布流程、`persist_noclobber`、`commit.lock`、恢复校验均不动；不加依赖、不引入 FFI。

## 二、修前失败样本

没有掉电环境下的可复现失败样本——目录项未持久化只在真实掉电后显现。可核对的修前事实是 `0.3.38` 的 `sync_dir` 在 Windows 为空函数体：不刷新目录、不返回结果，本批的单测在旧代码上无法编译（返回类型从 `()` 变为 `bool`）。

## 三、风险与决策

1. **风险：目录句柄打不开或刷新被拒。** Windows 打开目录必须带 `FILE_FLAG_BACKUP_SEMANTICS`，`FlushFileBuffers` 还要求句柄具备写访问权。决策：实现前先用 `CreateFileW` + `FlushFileBuffers` 探测本机 NTFS（项目目录与 `%TEMP%` 均 err=0），再用 std 的 `custom_flags(FILE_FLAG_BACKUP_SEMANTICS)` + `read(true)` + `write(true)` + `sync_all` 落地，写访问权由 `write(true)` 提供。
2. **风险：把“读 + 写打开目录”误解为要写目录内容。** 读写只是句柄访问权，`sync_all` 不写任何数据，目录内容不变。
3. **风险：把同步失败升级为错误会改变发布语义。** 修前 Unix 同样“尽力同步”；决策：本批只让成败可观测并纳入单测，`Plan::save` 继续忽略返回值，失败处理留给 FS-01 后续。

## 四、实现期修正

无：补丁一次通过格式、严格 Clippy 与 Rust 测试门禁；全量验证（Debug / Release 两轮 Python 套件 + 覆盖率）一次通过。

## 五、结果

- `python scripts/verify.py`：格式、严格 Clippy、Rust 测试全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 233 tests ... OK`。
- Rust **133 单测**（+1：`sync_dir_flushes_and_reports_failures`）+ **11** 离线集成；Python **233**。
- `python scripts/coverage.py`：LLVM 行覆盖 **9733/10490 = 92.80%**（门禁 85%）。
- Release `rcc 0.3.39`，**10,833,408 字节（10.33 MiB）**（与 `0.3.38` 相同）。

## 六、未实测与边界

- 真实断电/掉电未验证；非 NTFS 文件系统（FAT32/exFAT、网络驱动器）未测。
- `Plan::save` 仍忽略 `sync_dir` 返回值；外部非协作进程竞态、`persist_noclobber` 失败路径、强杀窗口孤儿检查点、Unix 特殊位/ACL 等 FS-01 其余边界不变。

# 85 · 检查点发布失败闭合复核

日期：2027-01-01 · 版本：`0.3.40` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[81 · 检查点发布失败闭合](../81-checkpoint-publish-fail-closed.md)、[OPEN-ITEMS · FS-01](../OPEN-ITEMS.md)。

## 一、范围

`src/edit.rs`：`Plan::save` 发布段改调 `publish`；`fn publish`（`persist_noclobber` 失败 → `STORAGE`；`sync_dir` 失败 → 删除刚发布的 `rcc-<16位>` 并返回 `STORAGE`）；单测 `publish_rejects_existing_target` / `publish_fails_closed_when_dir_unsyncable` 与辅助 `make_unsyncable`。`tests/edit.py`：e2e `test_guarded_store_dir_fails_closed`。版本 `0.3.40`。发布流程顺序（staging → 数据 `sync_all` → 改名发布 → 目录同步）、`commit.lock` 协议、`restore` 校验与错误文本语义不变；不加依赖、不引入 FFI。

## 二、修前失败样本

`publish_fails_closed_when_dir_unsyncable` 在 `0.3.39` 代码上可复现失败：守卫令 `sync_dir` 返回 `false`，但 `Plan::save` 丢弃该返回值、发布路径仍返回 `Ok(path)`——检查点已发布且 id 已返回，单测断言 `rcc-late` 不存在即失败。`persist_noclobber` 失败分支修前后行为相同（同返 `STORAGE`），本批的差异是该路径首次获得稳定触发手段（e2e 句柄守卫）。

## 三、风险与决策

1. **风险：目录句柄守卫挡不住 `sync_dir`。** NTFS 探针证实带 `FILE_FLAG_BACKUP_SEMANTICS` 的重开绕过共享冲突，句柄守卫只能挡目录内改名（err 32）。决策：e2e 用 share=0 句柄守卫命中 `persist_noclobber` 失败分支；`sync_dir` 失败分支由单测用 ACL/权限守卫触发——Windows `icacls /deny *S-1-1-0:(WA)`（本机复核：deny 后按 `sync_dir` 参数重开失败 err=5，单测真实命中而非跳过）、Unix `chmod 0o300`（GitHub Actions 回归）。
2. **风险：`icacls` 在部分系统不生效（策略限制）。** `make_unsyncable` 内置自检：加守卫后 `sync_dir` 仍成功即清理并返回 `None`，测试优雅跳过而不是假绿。
3. **风险：失败闭合改变发布语义。** `0.3.39` 是“尽力同步、仍返回 id”。决策：目录项未 flush 时掉电可能丢检查点，返回可能失效的 id 违反“检查点可用于恢复”的契约；保持 store 干净比返回 bogus id 好。
4. **决策：两条失败统一 `STORAGE`（`Checkpoint unavailable`）。** 对用户都是“检查点不可用”，CLI 语义保持单一。

## 四、实现期修正

首次门禁失败两处：`E0373 closure may outlive the current function, but it borrows dir` 与 `Box<dyn FnOnce()>` 隐含 `'static` 不满足——`icacls` 闭包改为显式收 `(dir: &Path, args: &[&str])` 参数、返回的恢复闭包持 `dir.to_path_buf()`，unix 分支失败路径就地恢复 `0o700`。

## 五、结果

- `python scripts/verify.py`：格式、严格 Clippy、Rust 测试全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 234 tests ... OK`。
- Rust **135 单测**（+2：`publish_rejects_existing_target`、`publish_fails_closed_when_dir_unsyncable`）+ **11** 离线集成；Python **234**（+1：`test_guarded_store_dir_fails_closed`），合计 **380**。
- `python scripts/coverage.py`：LLVM 行覆盖 **9778/10536 = 92.81%**（门禁 85%）。
- Release `rcc 0.3.40`，**10,833,920 字节（10.33 MiB）**（`0.3.39` 为 10,833,408）。

## 六、未实测与边界

- Windows e2e 的句柄守卫命中 `persist_noclobber` 失败分支；`sync_dir` 失败分支仅由单测覆盖，e2e 未直接触发。
- `publish` 删除已发布文件失败时静默忽略（`let _`），理论上可能留下合法名字的孤儿 `rcc-*`；强杀窗口遗留孤儿检查点的既有边界不变。
- 外部非协作进程仍可在 `check()` 与落盘/检查点读写间替换内容（`commit.lock` 只协调 RCC 进程）。
- 真实断电/掉电未验证；非 NTFS 文件系统（FAT32/exFAT、网络驱动器）未测；Unix chmod 守卫路径由 GitHub Actions 回归。
- Unix 特殊位/ACL/xattr/硬链接与多文件事务不覆盖；仅支持可信且稳定的状态目录。

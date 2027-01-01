# 81 · 检查点发布失败闭合（FS-01 第三批）

日期：2027-01-01 · 版本：`0.3.40` · 平台：Windows 11 x86_64 MSVC（本地实测）

[OPEN-ITEMS](OPEN-ITEMS.md) 的 FS-01 在 `0.3.39` 第二批（[80](80-windows-checkpoint-dir-sync.md)）把目录同步的成败变成可观测返回值后，留有两条边界：`Plan::save` 仍忽略该返回值——`sync_dir` 失败时检查点已发布、返回值却是成功的 id；`persist_noclobber` 失败路径没有稳定触发手段。本批把发布段抽成 `publish` 并失败闭合，两条失败统一进入 `Checkpoint unavailable`。只改 `src/edit.rs` 与测试，不加依赖、不引入 FFI。

## 一、问题

| # | 现象（`0.3.39`） | 后果 |
|---|---|---|
| 1 | `Plan::save` 在 `persist_noclobber` 改名发布后调用 `sync_dir(&dir)` 并丢弃返回值 | 目录同步失败时返回的 `(id, path)` 指向一个“目录项未落盘”的检查点：掉电后 `restore` 该 id 可能失败，而会话已把它当作可恢复检查点 |
| 2 | `persist_noclobber` 失败只有源码级分支，无稳定触发测试 | “失败时返回 `STORAGE`、不留半成品”的契约无法锁定 |

## 二、行为

1. `Plan::save` 的发布段抽成 `fn publish(file: NamedTempFile, dir: &Path, id: &str) -> Result<PathBuf>`：
   - `persist_noclobber` 失败 → `STORAGE`（staging 临时文件由 `tempfile` 的 `Drop` 清理）；
   - `sync_dir(dir)` 失败 → 删除刚发布的 `rcc-<16位>` 并返回 `STORAGE`。失败闭合的理由：目录项未 flush 时断电可能丢检查点，与其返回可能失效的 id，不如保持 store 干净、让本次编辑失败。
2. 新单测：`publish_rejects_existing_target`（目标已存在 → 报错且既有文件不变）、`publish_fails_closed_when_dir_unsyncable`（守卫下报错、`rcc-late` 未落盘、目录被清空）。
3. 测试辅助 `make_unsyncable`：Windows 用 `icacls /deny *S-1-1-0:(WA)` 拒 `FILE_WRITE_ATTRIBUTES`，令 `sync_dir` 的读写打开失败；Unix 用 `chmod 0o300` 去读权限；其它平台返回 `None`。内置自检：加守卫后 `sync_dir` 仍成功（策略不允许 deny 等）即清理并返回 `None`，测试优雅跳过；恢复闭包移除 deny / 还原权限。
4. 新 e2e `tests/edit.py::test_guarded_store_dir_fails_closed`：Windows 用 `CreateFileW(GENERIC_WRITE, share=0, FILE_FLAG_BACKUP_SEMANTICS)` 独占持有检查点目录，Unix 用 `chmod 0o300`；守卫下 `edit --apply` 批准 → `Checkpoint unavailable`、目标文件不变；释放守卫后 store 无 `rcc-*` 残留，重试 apply 成功且恰有一个检查点。Windows 守卫命中 `persist_noclobber` 失败分支（目录内改名被 sharing violation 拒绝），Unix 命中 `sync_dir` 失败分支。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| 修前代码路径 | `sync_dir` 失败时 `Plan::save` 仍返回成功 id（`publish_fails_closed_when_dir_unsyncable` 在旧代码上会失败） |
| NTFS 探针：`GENERIC_WRITE+BACKUP_SEMANTICS` 目录守卫（share=0 与 share=R） | 均挡目录内改名（err 32 sharing violation），share=0 额外挡 `listdir`；带 `BACKUP_SEMANTICS` 重开目录不被挡——句柄守卫只能触发 `persist_noclobber` 失败 |
| NTFS 探针：`icacls /deny *S-1-1-0:(WA)` 后按 `sync_dir` 参数重开目录 | 打开失败（本机验证 deny 生效，单测真实命中而非跳过） |
| 单测（Windows，icacls） | `publish` 报错、`rcc-late` 不存在、目录清空 |
| 单测（Unix，chmod） | 由 GitHub Actions 回归 |
| e2e（Windows，share=0 句柄守卫） | `Checkpoint unavailable`、文件未变、释放后无残留、重试成功 |

**未实测**：真实断电/掉电；非 NTFS 文件系统。

## 四、为什么不是别的做法

- **`sync_dir` 失败仍返回 id（维持 `0.3.39` 行为）**：返回的 id 可能掉电后失效，违反“检查点可用于恢复”的契约；`0.3.39` 特意把成败做成返回值，就是为这一步的处理策略铺路。
- **只告警不失败**：告警到 stderr 不改变“返回成功 id”的事实，同样的契约问题。
- **用目录句柄守卫（share=0）触发 `sync_dir` 失败**：探针证明 `FILE_FLAG_BACKUP_SEMANTICS` 重开绕过共享冲突，句柄守卫挡不住 `sync_dir`；触发手段必须用 ACL/权限。
- **两种失败用不同错误文本**：对用户都是“检查点不可用”，统一 `STORAGE` 保持 CLI 语义单一。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/edit.rs` | `Plan::save` 发布段改调 `publish`；`fn publish`（`persist_noclobber` 失败 → `STORAGE`；`sync_dir` 失败 → 删文件 + `STORAGE`）；单测 `publish_rejects_existing_target` / `publish_fails_closed_when_dir_unsyncable` 与辅助 `make_unsyncable` |
| `tests/edit.py` | e2e `test_guarded_store_dir_fails_closed` |
| `Cargo.toml` | 版本 `0.3.39` → `0.3.40` |

## 六、验收条件

- `publish` 的两条失败分支都有单测；e2e 锁定守卫下的失败闭合、无残留与恢复重试。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、Debug 与 Release 两轮 Python 套件、覆盖率门禁。结果记在[复核](review/85-checkpoint-publish-fail-closed.md)。

## 七、已知边界

- Windows e2e 的句柄守卫命中 `persist_noclobber` 失败分支；`sync_dir` 失败分支仅由单测覆盖，e2e 未直接触发。
- `publish` 删除已发布文件失败时静默忽略（`let _`），理论上可能留下合法名字的孤儿 `rcc-*`；强杀窗口遗留孤儿检查点的既有边界不变。
- 外部非协作进程仍可在 `check()` 与落盘/检查点读写间替换内容（`commit.lock` 只协调 RCC 进程）。
- 真实断电/掉电未验证；非 NTFS 文件系统未测。
- Unix 特殊位/ACL/xattr/硬链接与多文件事务不覆盖；仅支持可信且稳定的状态目录。

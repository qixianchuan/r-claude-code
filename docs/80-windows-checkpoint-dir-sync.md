# 80 · Windows 检查点目录同步（FS-01 第二批）

日期：2027-01-01 · 版本：`0.3.39` · 平台：Windows 11 x86_64 MSVC（本地实测）

[OPEN-ITEMS](OPEN-ITEMS.md) 的 FS-01 在 `0.3.9` 第一批（[50](50-state-checkpoint-durability.md)）之后留有一条边界：检查点数据本体已经 `sync_all`，但“检查点目录项是否落盘”在 Windows 上从未处理——目录同步只有 Unix 分支，Windows 是空函数。本批给 Windows 补上目录句柄刷新。只改 `src/edit.rs`，不加依赖、不引入 FFI。

## 一、问题

| # | 现象（`0.3.38`） | 后果 |
|---|---|---|
| 1 | 检查点发布的最后一步是在检查点目录里把 `.rcc-stage-<16位>` 改名为 `rcc-<16位>`；数据本体有 `sync_all`，目录项的刷新只有 Unix 做 | Windows 上“检查点已发布”与“目录项已落盘”之间有缝隙：掉电后最近一次检查点可能整体消失（不会出现半截内容，数据已同步） |
| 2 | `sync_dir` 不返回结果，目录同步的成败无从观测、无法单测 | Windows 侧只能记“未同步”，修了也无法验证 |

## 二、行为

1. `sync_dir` 从“Unix 同步、其余平台空操作”改为三平台分支，统一返回 `bool`（目录刷新调用是否成功完成）：
   - **Unix**：打开目录 + `sync_all`，行为与 `0.3.9` 一致，只是把结果报告出来；
   - **Windows**：`OpenOptions` 以读 + 写访问并带 `FILE_FLAG_BACKUP_SEMANTICS`（`0x0200_0000`）打开目录句柄，再 `sync_all`——Windows 上 `sync_all` 映射到 `FlushFileBuffers`；打开目录必须带该标志，而 `FlushFileBuffers` 要求句柄具备写访问权；
   - **其它平台**：返回 `false`，与 `0.3.38` 的空实现等效（仍然没有目录同步）。
2. 实现只用标准库（`std::os::windows::fs::OpenOptionsExt::custom_flags`），无 FFI、无 unsafe、无新依赖。
3. `Plan::save` 的调用点不变：发布流程（staging → 数据 `sync_all` → `persist_noclobber` 改名 → 目录同步）的顺序与语义不动，目录同步失败不改变检查点发布结果——本批只把成败变成可观测、可测试的返回值。
4. 新单测 `sync_dir_flushes_and_reports_failures`：真实临时目录返回 `true`，不存在的路径返回 `false`。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| 修前：Windows 的 `sync_dir` | 空函数体，检查点目录从不刷新 |
| 本机 NTFS 探测（`CreateFileW` + `FlushFileBuffers` 直接调用） | 项目目录与 `%TEMP%` 均成功（err=0），NTFS 接受对目录句柄的刷新 |
| 单测：tempdir 目录 | 返回 `true` |
| 单测：不存在的路径 | 返回 `false` |

**未实测**：真实断电/掉电后目录项是否恢复；非 NTFS 文件系统（FAT32/exFAT、网络驱动器）上目录句柄刷新的行为。

## 四、为什么不是别的做法

- **继续留空**：数据本体与目录项的持久性层级不对齐，掉电窗口内的检查点等于没发布。
- **用 kernel32 FFI 直调 `FlushFileBuffers`**：`src/sandbox.rs` 已有 FFI 先例，但“打开目录 + 刷新”用 std 的 `custom_flags` + `sync_all` 就是同一件事，免 unsafe、免 extern 声明。
- **把目录同步失败升级为 `Plan::save` 的错误**：修前 Unix 也只是“尽力同步”，没有已知失败后果的样本；先让成败可观测，处理策略留给 FS-01 后续批次。
- **顺带处理 FS-01 其它边界**（外部非协作进程竞态、`persist_noclobber` 失败路径、Unix 特殊位/ACL）：与本批无关，仍在 [OPEN-ITEMS](OPEN-ITEMS.md)。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/edit.rs` | `sync_dir`：unix / windows / 其它三 cfg 分支并返回 `bool`；windows 分支用 `OpenOptions::custom_flags(FILE_FLAG_BACKUP_SEMANTICS)` + `sync_all`；新增单测 `sync_dir_flushes_and_reports_failures` |

## 六、验收条件

- 单测覆盖成功与失败两条路径；既有检查点、编辑与会话回归全部通过。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、Debug 与 Release 两轮 Python 套件、覆盖率门禁。结果记在[复核](review/84-windows-checkpoint-dir-sync.md)。

## 七、已知边界

- **真实断电/掉电仍未验证**：本批保证的是 Windows 上对检查点目录句柄执行了与文件数据同级的刷新调用；掉电后目录项是否恢复仍以实际断电测试为准（需要专门硬件/流程，留在 FS-01）。
- **`Plan::save` 仍忽略 `sync_dir` 的返回值**：同步失败不阻断检查点发布，与 Unix 修前行为一致。
- **非 NTFS 文件系统未测**；非 Unix/Windows 平台依旧没有目录同步。
- FS-01 其余边界不变：外部非协作进程竞态、`persist_noclobber` 失败路径、强杀窗口遗留的合法 `rcc-*` 孤儿、Unix 特殊位/ACL/xattr/硬链接。

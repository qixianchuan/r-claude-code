# 50 · 状态目录检查点原子发布与中断恢复（FS-01 第一批）

日期：2026-12-31 · 版本：`0.3.9` · 平台：Windows x86_64 MSVC（实测）

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **FS-01（P1）**，是 [09 · 文件提交竞争](review/09-file-commit.md) 之后对状态目录写入的耐久性加固。现有 `Plan::apply` 已在 `~/.rcc/commit.lock` 下完成“复核原文 → 暂存目标文件 → 保存检查点 → 替换目标”，但检查点自身有两个缺口：写入期间以最终名 `rcc-<16位随机>` 直接暴露在半截状态；进程被强杀后遗留的半截 `rcc-*` 或临时文件无法区分/清理。本批只收紧检查点发布与清理边界，**不改变检查点格式、`commit.lock` 协议或编辑/恢复交互语义**。

## 行为

### 检查点 staging 与原子发布

- `Plan::save` 在持有 `commit.lock` 期间，先在 `~/.rcc/checkpoints` 创建 `.rcc-stage-<16位随机>` 临时文件，写入检查点 JSON 并 `sync_all`。
- 从临时文件名提取 16 位随机后缀组成最终 id `rcc-<16位>`，用 `persist_noclobber` 原子发布到最终路径；若最终名已存在（极小概率碰撞）返回 `Checkpoint unavailable`，**不覆盖**已有检查点、不替换目标文件。
- `restore` 的 id 校验保持 `rcc-` + 16 位字母数字，`.rcc-stage-*` 永远不是合法检查点 id。
- `cfg(unix)` 下 `persist_noclobber` 成功后打开检查点目录并 `sync_all`，缩小断电后目录项丢失窗口；Windows 为空实现（标准库未暴露目录句柄同步）。

### 提交锁内清理遗留 staging

- 每次 `Plan::save` 拿到 `commit.lock` 后，调用 `cleanup_staging` 遍历检查点目录，只删除 `.rcc-stage-` 前缀的**普通非链接文件**；目录读取失败时跳过清理，不影响本次保存。
- 因为所有遵守协议的 RCC 提交都在同一把 `commit.lock` 内，此时存在的 `.rcc-stage-*` 只可能来自被强杀/崩溃的上一次保存；合法 `rcc-*` 检查点、链接与目录不会被清理。
- 仅支持可信且稳定的状态目录；外部非协作进程在检查点读写间替换内容不在保证范围内。

### 保持不变

- `Plan::apply` 审批后取 `~/.rcc/commit.lock`、锁竞争返回 `Another RCC commit is busy; preview again`、`check()` 二次复核、目标文件 staging/权限复制、只读目标拒绝、提交失败删除未用检查点、`restore` 身份与损坏校验、`deny_unknown_fields`、旧版检查点无 `operation` 兼容均保持原行为。
- 检查点 JSON 字段与目录结构不变，已有检查点可继续 restore。
- 检查点文件名长度/字符规则不变（`rcc-` + 16 位字母数字）。

## 为什么不是别的做法

- **不在 `keep()` 前直接使用最终名**：即便写完才打印 id，目录里仍短暂出现半截合法文件，崩溃后更难区分完整/半截；staging 前缀让“未发布”在文件名上可识别。
- **不自动删除孤儿 `rcc-*`**：合法命名检查点可能被用户保留用于恢复；现有检查点没有过期/所有者元数据，按时间清理会误删。只回收带明确 staging 前缀的临时文件。
- **不改 `commit.lock` 粒度**：会话写入已有每会话 `.lock`，编辑/检查点已有全局 `commit.lock`；新增跨目录锁会引入锁顺序/死锁面，收益仅是协调更多非协作写入，不符合“仅支持可信稳定目录”的边界。
- **不模拟断电**：单机自动化无法真实断电；用遗留 `.rcc-stage-*` 文件模拟中断现场，验证下一次正常提交的清理与恢复；Unix 目录 `sync_all` 只做代码路径，Windows 实测不覆盖。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/edit.rs` | staging 前缀与清理辅助、Unix 目录同步辅助、`Plan::save` 改成 staging 写 + `persist_noclobber` 发布 | `STAGE_PREFIX`、`cleanup_staging`、`sync_dir`、`Plan::save` |
| `tests/edit.py` | 强杀持锁进程后锁释放、只读目标拒绝、遗留 staging 清理与合法检查点保留 | `test_commit_lock_released_after_forced_termination`、`test_readonly_target_is_rejected_without_checkpoint`、`test_stale_staging_is_cleaned_without_touching_checkpoints` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.8` → `0.3.9`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Rust 单测保持 107 项（本批改动由 Python 集成测试覆盖）；既有 `exact_size_and_overlapping_matches` 通过。
- Python 新增 3 项（`tests/edit.py`，总计 32 项）：
  - `test_commit_lock_released_after_forced_termination`：独立子进程打开 `commit.lock` 加排他锁并输出 `locked`；RCC 确认后返回 `busy` 且原文不变；强杀子进程后 `apply` 成功写入修改。
  - `test_readonly_target_is_rejected_without_checkpoint`：目标文件只读时 `apply` 退出 2、`Read-only file`、原文不变、未创建 `checkpoints` 目录；随后恢复可写属性。
  - `test_stale_staging_is_cleaned_without_touching_checkpoints`：先生成并恢复一个检查点，放置 `.rcc-stage-stale` 半截文件；`restore` 用该名字得到 `Checkpoint unavailable`；下一次 `apply` 清理 stale staging、保留旧合法检查点、生成新检查点，目录中只剩两个 `rcc-*` 文件。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **107 单测 + 11 离线集成 = 118**，Python 各 **208**，合计 **326**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio9 network40 providers16 rules9 search6 session41 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8031/8676 = 92.57%**（`0.3.8` 为 8007/8648 = 92.59%；`edit.rs` 377 行/30 未覆盖=92.04%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.9`，`rcc.exe` **10,689,024 字节（10.19 MB）**（`0.3.8` 10,628,096 字节，+60,928 / +0.57%）。
- 真实模型：本机无可用 key，未运行 `accept_real.py`；最近真实记录仍为 `0.3.2` 的 8/8。

## 已知边界（FS-01 残留）

- **外部非协作进程竞态**：`commit.lock` 只协调遵守协议的 RCC 进程；其他进程仍可在 `check()` 与 `persist`/`remove_file` 之间替换目标或检查点。仅支持可信且稳定的目录，不承诺防御恶意并发写者。
- **真实断电**：未做硬件断电/掉电注入；Unix 目录 `sync_all` 仅覆盖代码路径，Windows 未调用目录句柄同步；断电后的目录项/数据持久性不承诺。
- **强杀窗口**：在 `persist_noclobber` 成功后、目标替换前被强杀会留下一个内容完整的未使用 `rcc-*` 检查点；当前不自动回收合法命名孤儿。
- **`persist_noclobber` 失败路径**未在自动化中稳定触发；失败清理依赖 `PersistError` Drop 与下次 `cleanup_staging`。
- **权限元数据**：目标文件只读拒绝已测；Unix 特殊位/ACL/xattr/硬链接关系与多文件事务仍不覆盖（与 [10 · 编辑](10-edit.md) 约束一致）。

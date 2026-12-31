# 52 · 状态目录检查点原子发布与中断恢复（FS-01 第一批）

日期：2026-12-31 · 版本：`0.3.9` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **FS-01（P1）** 与 [09 · 文件提交竞争](09-file-commit.md)。现有 `Plan::apply` 已在 `~/.rcc/commit.lock` 下串行化协作进程的提交（复核原文 → 暂存目标文件 → 保存检查点 → 替换），但检查点本身仍有三个耐久性缺口：

1. `Plan::save` 直接用最终名字 `rcc-<16位随机>` 在 `~/.rcc/checkpoints` 中创建临时文件并边写边 `sync_all`，写入期间向目录暴露一个可能半截的合法检查点名；进程被强杀时还会留下半截 `rcc-*` 文件。
2. 强杀留下的暂存文件永远不会被清理；没有区分“正在写”的临时文件与“已完成”的检查点。
3. 提交锁在进程被强杀后的释放、只读目标权限拒绝都缺少专门回归（现有测试只覆盖正常持锁退出）。

本批不改变检查点格式、`commit.lock` 协议或编辑/恢复流程语义，只收紧检查点发布与清理边界。

## 范围与决策

- **检查点先写 staging 名再原子发布**：`Plan::save` 在 `commit.lock` 内创建 `.rcc-stage-<16位随机>` 临时文件，写完 JSON、`sync_all` 后 `persist_noclobber` 到最终 `rcc-<16位随机>`；`restore` 的 id 校验仍只接受 `rcc-` + 16 位字母数字，staging 名永远不会被当作检查点。
- **在提交锁内清理遗留 staging**：每次 `Plan::save` 拿到 `commit.lock` 后，扫描检查点目录中 `.rcc-stage-` 前缀的普通非链接文件并删除；因为所有正常 RCC 提交都在同一把 `commit.lock` 内，此时存在的 staging 只可能来自被强杀的上一次写入（仅支持可信且稳定的状态目录，外部非协作写入不在保证内）。
- **Unix 目录项同步**：`persist_noclobber` 成功后在 `cfg(unix)` 下打开父目录并 `sync_all`，降低断电后目录项丢失窗口；Windows 跳过（Rust 标准库未暴露目录句柄同步，保持既有边界并在文档注明）。
- **不新增状态目录锁**：会话写入已有每会话 `.lock`，文件编辑与检查点写入已有 `commit.lock`；本批不改变锁粒度，避免引入跨目录锁顺序与死锁面。
- **不变语义**：预览、六位确认、`check()` 二次复核、检查点 JSON 字段与 `deny_unknown_fields`、`restore` 身份/损坏校验、提交失败删除未用检查点、只读目标拒绝、目标文件权限复制均保持不变。

## 风险

1. **staging 清理误删**：清理只删除普通非链接文件；若同目录存在外部进程伪造 `.rcc-stage-*` 会被删，属于“仅支持可信稳定的状态目录”的既有边界；目录读取失败只跳过清理，不影响本次保存。
2. **persist_noclobber 失败**：理论上 16 位随机名碰撞极低；失败返回 `Checkpoint unavailable`，不覆盖已有检查点，错误临时文件尽力删除，目标文件未被替换且 `apply` 返回错误。
3. **强杀窗口**：若在 `persist_noclobber` 后、目标替换前被强杀，会留下一个合法检查点文件（内容完整）但没有替换目标文件，与原行为一致；下一次正常提交不会把合法 `rcc-*` 当 staging 清理。
4. **断电测试边界**：无法在单机自动化中真实断电；用遗留 staging 文件模拟中断现场，Unix 目录 `sync_all` 只做代码路径覆盖，不承诺硬件断电语义。

## 验收口径

- `Plan::save` 只产生 `rcc-` + 16 位字母数字最终名；正常提交后检查点可预览/恢复，损坏与旧格式测试保持通过。
- 预先在检查点目录放置 `.rcc-stage-stale` 与一个合法命名 `rcc-` 检查点，提交后 staging 被清理、已有合法检查点保留、新检查点生成并可恢复。
- Python 新增：只读目标拒绝且无检查点/原文件不变；独立持锁进程被强杀后 `commit.lock` 释放，下一次提交成功且不留 staging。
- `verify.py` Debug/Release、`coverage.py`、版本 `0.3.9`、真实模型未重跑（本机无 key）按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/edit.rs`：
  - `STAGE_PREFIX = ".rcc-stage-"`（382）；`cleanup_staging`（384）只在 `Plan::save` 拿到 `commit.lock` 后调用，遍历检查点目录，仅删除 `.rcc-stage-` 前缀的普通非链接文件；`sync_dir`（406）在 `cfg(unix)` 下打开目录 `sync_all`，Windows 为空实现（411）。
  - `Plan::save`（291）改为创建 `.rcc-stage-<16位随机>` 临时文件，从文件名提取随机后缀生成最终 id `rcc-<16位>`；写完 JSON + `sync_all` 后 `persist_noclobber` 到最终路径（337），失败返回 `Checkpoint unavailable`，不覆盖已有检查点；目录同步后返回 `(id, path)`。
  - `Plan::apply`（222）锁顺序、`check()` 二次复核、staging 目标文件、权限复制、只读拒绝、提交失败删除未用检查点、`restore` 校验与 `deny_unknown_fields` 均未改；检查点格式未变。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **107 单测 + 11 离线集成 = 118**，Python 各 **208（+3，edit 32）**，合计 **326**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8031/8676 = 92.57%**（`0.3.8` 为 8007/8648 = 92.59%，edit.rs 377 行/30 未覆盖=92.04%）；Release `rcc 0.3.9` **10,689,024 字节（10.19 MB）**，较 `0.3.8` 10,628,096 字节 +60,928 字节（+0.57%）。
- **回归明细**：
  - `test_commit_lock_released_after_forced_termination`（`tests/edit.py`）：独立 Python 子进程打开 `commit.lock` 加排他锁并输出 `locked`，RCC `edit --apply` 确认后得到 `busy` 且原文不变；父进程强杀持锁子进程后释放锁，再次 `apply` 成功并写入修改。
  - `test_readonly_target_is_rejected_without_checkpoint`：目标文件设为只读后 `apply` 退出码 2、stderr 含 `Read-only file`、原文不变、未创建 `checkpoints` 目录；结束后恢复可写以清理临时目录。
  - `test_stale_staging_is_cleaned_without_touching_checkpoints`：先生成并恢复一个检查点，再在 `checkpoints` 目录放置 `.rcc-stage-stale` 半截文件；`restore` 用该名字被拒绝（`Checkpoint unavailable`）；下一次 `apply` 清理 stale staging、保留旧合法检查点、生成新检查点，目录中只剩两个 `rcc-*` 检查点且新修改生效。
  - 既有 `test_concurrent_rcc_commit_lock`、`test_damaged_checkpoint_cannot_turn_edit_into_delete`、`test_legacy_checkpoints_require_explicit_before`、`test_checkpoint_failure`、`test_replace_failure_discards_uncommitted_checkpoint`、`test_restore_conflict_and_identity` 等全部通过。
- **验收对照**：检查点只以 `rcc-` + 16 位最终名发布；staging 遗留物在下次正常提交清理且不误删合法检查点；强杀后锁自动释放且后续提交成功；只读目标拒绝且无检查点；Unix 目录同步已写但 Windows 实测不覆盖该分支。

## 非阻塞观察

1. **真实断电/崩溃窗口仍不可完全自动化**：staging 文件模拟中断现场只能覆盖“遗留 `.rcc-stage-*` 被清理”；无法验证硬件掉电后目录项与文件数据持久性；Unix 目录 `sync_all` 分支在本机 Windows 未执行。
2. **强杀发生在 `persist_noclobber` 之后、目标替换之前**会留下一个合法但未使用的 `rcc-*` 检查点（内容完整），与旧行为一致；未增加孤儿合法检查点回收策略（没有可靠的所有者/过期元数据，贸然删除有风险）。
3. **外部非协作进程**仍可在检查点读取与校验之间替换文件；`commit.lock` 只协调遵守协议的 RCC 进程，符合“仅支持可信且稳定的状态目录”的既有边界。
4. **`persist_noclobber` 失败路径**（16 位随机名碰撞或目录权限突变）未在自动化中稳定触发；代码返回 `Checkpoint unavailable` 且不会覆盖已有检查点，`PersistError` 的临时文件依赖 Drop/下次清理。
5. **Windows 目录项持久性**：未调用平台目录句柄同步；Release 体积 +60,928 字节（+0.57%）未逐项归因。

## 结论

**通过，可提交。** `0.3.9` 把检查点发布从“最终名下边写边持久化”改为“提交锁内写 staging → 同步 → 原子发布”，并在提交锁内清理强杀遗留的 `.rcc-stage-*`；补上强杀后锁释放、只读目标拒绝、遗留 staging 清理三组回归。检查点格式、`commit.lock` 协议、编辑/恢复流程与既有损坏/旧格式测试全部保持不变。Rust 107 单测 + 11 离线集成与 Python 208 项测试全绿，LLVM 行覆盖 92.57%，版本 `0.3.9` 纯数字递增；真实断电、Unix 目录同步与孤儿合法检查点列为非阻塞观察。


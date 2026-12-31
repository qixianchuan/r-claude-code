# 54 · 会话清理 `/sessions prune`（STORE-02 第二批）

日期：2026-12-31 · 版本：`0.3.11` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **STORE-02** 剩余项“自动清理/清理策略”。现有会话只自动写入、无任何清理入口；手动删除 `.jsonl` 虽可行但容易误删当前会话或正在被其他进程持有的会话。本批新增显式 REPL 命令 `/sessions prune KEEP`，按当前目录列出会话并删除最旧的超出部分。

## 改前评审

### 范围

- `src/session.rs`：新增 `pub fn prune(keep: usize, current: Option<&str>) -> Result<(usize, usize, usize)>`，复用 `list()` 的当前目录过滤与最近优先排序。
- `src/repl.rs`：`/sessions prune KEEP` 分支与 `HELP` 文案；参数范围 `0..=100000`，非法/缺失参数打印用法。
- `tests/session.py`：保留最新、`KEEP=0` 保护当前会话、忙碌会话跳过与释放后重试、用法校验。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.10` → `0.3.11`。
- 文档：新增设计文档与复核文档，同步 README 等计数（命令仍为 17，子命令扩展；测试/覆盖指标更新）。

### 决策

1. **只删当前目录可见的有效会话**：使用 `list()`，它只返回当前 `cwd` 且 meta/id/内容可校验的 `.jsonl`；损坏文件、其他目录会话、检查点、`.lock` 文件均不动。
2. **最近优先保留 `KEEP` 个**：`entries` 已按 `Summary` 降序（最近优先），跳过前 `keep` 个；`KEEP=0` 表示除当前会话外全删；上限 100000 防止误输超长数字但无实际意义（仍接受 0）；非法参数不发任何删除。
3. **当前会话强制保护**：REPL 传入当前会话 id（`(new)` 视为无），即使 `KEEP=0` 或当前会话意外排在保留范围外也不删除。
4. **删除前拿会话锁**：对每个待删 id 调用 `Log::lock(id)`（`try_lock`）；拿到锁说明没有活跃 RCC 会话持有它，再删除 `{id}.jsonl`。锁忙（`"Session busy"`）跳过并计入 `skipped`，不报错、不删除；其他列表/锁/删除 IO 错误返回静态错误并中止（已删部分不回滚）。
5. **不删除 `.lock`**：删除 `.jsonl` 时仍持有锁文件句柄（Windows 无法删除打开文件，Unix 删除会制造孤儿锁/竞争）；保留空 `.lock` 不影响后续使用（新会话使用新 id，可能随手动清理回收）。
6. **输出**：`Removed {removed} sessions (kept {kept}, skipped {skipped} busy)`，`kept = total - removed`（包含 `skipped`）；经 `print_safe` 输出；用法 `Usage: /sessions prune KEEP (0..=100000)`。

### 风险

1. **误删风险**：用户显式 `prune` 且只删最旧；保护当前会话；忙碌会话跳过；但 `KEEP=0` 会删除当前目录所有其他有效会话，不可撤销（无回收站/备份）。只在文档与帮助明确语义，不提供自动清理。
2. **并发竞态**：`list()` 后到 `Log::lock(id)` 前目标可能被其他进程修改/缓存；`Log::lock` 拿到锁后再删，若拿到锁说明无活跃 RCC 持有；外改/损坏文件可能不在 `list()` 中，保持不动。非协作进程仍可能绕过锁写已删除路径（与状态目录可信边界一致）。
3. **部分失败不回滚**：列表、锁、删文件任何 IO 错误返回错误；此前已删除的会话不会恢复。`list()` 本身只读取有效会话，错误概率低。
4. **`.lock` 残留**：不会删除 `.lock`，长期可能残留空锁文件；文档注明手动清理方式，不影响功能。
5. **测试时序**：`list()` 排序依赖修改时间与 id；Python 用例创建会话间 `sleep(0.02)`，并验证保留的是最新内容；忙碌锁用 `msvcrt.locking` 模拟另一进程持有。

### 验收口径

- `/sessions prune` 缺参、非数字、超过 100000 均输出用法且不删除任何会话。
- 3 个有效会话 + `/sessions prune 1`：删除 2 个旧会话，保留最新 `newest`；输出 `Removed 2 sessions (kept 1, skipped 0 busy)`。
- 当前会话存在时 `/sessions prune 0`：当前会话不被删除，其它当前目录旧会话被清理；`/sessions` 只剩当前会话。
- 用排他锁持有旧会话 `.lock` 时 `/sessions prune 1`：输出 `Removed 0 sessions (kept 2, skipped 1 busy)`，两文件仍在；释放锁后重试删除旧会话，输出 `Removed 1 sessions (kept 1, skipped 0 busy)`，剩 1 个。
- `verify.py` Debug/Release、`coverage.py`、版本 `0.3.11`、真实模型未重跑（本机无 key）按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/session.rs`：
  - `pub fn prune(keep: usize, current: Option<&str>) -> Result<(usize, usize, usize)>`（374）：`list()` 返回当前目录有效会话（最近优先）；遍历 `entries`，跳过 `index < keep` 和 `Some(id) == current`；对其余 id 调 `Log::lock`，拿到锁后 `fs::remove_file(dir_path(id)?)` 并计数，`NotFound` 视为已不存在不报错，`Session busy` 计入 skipped，其他错误直接返回；返回 `(removed, total - removed, skipped)`。
  - 不删除 `.lock`、不触碰检查点/其他目录/损坏会话；未改 `list`/`Log::lock`/`Session` 存储逻辑。
- `src/repl.rs`：
  - `/sessions prune KEEP`（540）：仅当 `rest.len() == 1` 且解析为 `usize` 且 `<= 100_000` 才执行，否则打印 `Usage: /sessions prune KEEP (0..=100000)`；当前会话 id 非 `(new)` 时作为 `current` 传入；成功 `print_safe` 输出 `Removed N sessions (kept K, skipped S busy)`；`HELP` 增加 `/sessions prune KEEP` 说明。命令总数仍为 17（`/sessions` 子命令扩展）。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测 + 11 离线集成 = 119**，Python 各 **212（+2，session 45）**，合计 **331**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8127/8778 = 92.58%**（`0.3.10` 为 8098/8746 = 92.59%；`session.rs` 736 行/32 未覆盖=95.65%，`repl.rs` 505 行/65 未覆盖=87.13%）；Release `rcc 0.3.11` **10,700,288 字节（10.20 MB）**，较 `0.3.10` 10,693,632 字节 +6,656 字节（+0.06%）。
- **回归明细**：
  - `test_sessions_prune_keeps_newest_and_protects_current`（`tests/session.py`）：`/sessions prune`、`/sessions prune x`、`/sessions prune 100001` 均输出用法；创建 `older-one`/`older-two`/`newest` 三个会话后 `/sessions prune 1` 输出 `Removed 2 sessions (kept 1, skipped 0 busy)`，只剩 1 个日志，`/sessions` 只列 `newest` 不含 `older-one`；随后单进程内 `current-one` + `/sessions prune 0` 输出 `Removed 1 sessions (kept 1, skipped 0 busy)`，`/sessions` 只剩当前 `current-one`，日志数 1。
  - `test_sessions_prune_skips_busy_session`：创建 `old-busy`/`new-kept`，Python 对最旧 `.lock` 调 `msvcrt.locking(LK_NBLCK)` 加锁；`/sessions prune 1` 输出 `Removed 0 sessions (kept 2, skipped 1 busy)` 且两日志仍在；解锁后再 `/sessions prune 1` 输出 `Removed 1 sessions (kept 1, skipped 0 busy)`，剩 1 个日志。
  - 既有 `test_current_list_and_clear`、`test_export_*`、`test_save_retry_*`、`test_resume_*` 等 session 测试全部通过。
- **验收对照**：显式手动清理、保留最新 KEEP、当前会话保护、忙碌跳过、参数校验均满足；无自动清理/过期；数据删除后不可恢复。
- **全量验证波动说明**：本批全量 `verify.py` 首跑时既有 `shell::tests::timeout_stops_blocking_command` 与 `cancel_stops_blocking_command` 因机器负载出现 `elapsed < 4s` 断言失败（与 `session` 改动无关，两项测试/`shell.rs` 未改）；单独重跑 `shell::tests` 4/4 通过，随后完整 `verify.py`（Debug/Release）与 `coverage.py` 全部通过。已如实记录，未修改 shell 超时常量。

## 非阻塞观察

1. **不可恢复删除**：`prune` 直接 `remove_file`，无回收站/确认提示/归档；`KEEP=0` 可能一次清空当前目录全部其他会话；用户需自行先 `/export` 或 `git`/备份。
2. **`.lock` 残留**：不删除空 `.lock`；`sessions` 目录长期会积累 `.lock`，需手动清理或后续批次做安全回收。
3. **部分失败不回滚**：删除多个会话时若中途 IO 错误，之前已删的不会恢复；输出错误而非部分计数（除 busy skip 外）。
4. **竞态**：`list()` 与 `Log::lock()` 间目标可能被外改；拿到锁后 `NotFound` 静默跳过但 `kept` 按 `total - removed` 计算可能把已消失项算入 kept；非协作进程仍可绕过锁。
5. **列表过滤范围**：只清理当前 `cwd` 且内容可校验的会话；损坏/旧格式失败文件、其他项目目录会话不会在 `/sessions prune` 中显示或删除；`KEEP` 计数基于当前目录可见会话。
6. **无自动清理**：本批仅手动命令；自动过期/压缩归档仍属 STORE-02 剩余。

## 结论

**通过，可提交。** `0.3.11` 为 STORE-02 补上显式手动清理 `/sessions prune KEEP`：只处理当前目录有效会话、最近优先保留 KEEP、强制保护当前会话、删除前拿会话锁跳过忙碌项、参数与范围校验完整；不触碰 `.lock`/检查点/其他目录，不改变自动保存/恢复/导出行为。Rust 119（108 单测 + 11 离线集成）+ Python 212 = 331 测试全绿，LLVM 行覆盖 92.58%，版本 `0.3.11` 纯数字递增；不可恢复删除、`.lock` 残留、不可自动清理等列为非阻塞观察。

# 56 · 命令行 `rcc sessions prune KEEP`（STORE-02 第三批）

日期：2026-12-31 · 版本：`0.3.13` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **STORE-02**：`/sessions prune KEEP`（`0.3.11`）只在交互 REPL 中可用；无法在脚本/定时任务里非交互清理旧会话。本批把同一清理逻辑暴露为 `rcc sessions prune KEEP` 子命令，复用 `session::prune`，不新增清理规则。

## 改前评审

### 范围

- `src/repl.rs`：`start` 开头的 `sessions` 分派扩展为 `rcc sessions`（列出）与 `rcc sessions prune KEEP`（校验 `0..=100000` 后调用 `session::prune(keep, None)`，打印 `Removed N sessions (kept K, skipped S busy)`）；其他 `sessions` 参数返回 `USAGE`。
- `src/main.rs`：`USAGE` 增加 `rcc sessions prune KEEP` 说明。
- `tests/session.py`：新增 CLI 入口测试：非交互 `sessions prune 1` 清理旧会话、非法参数退出码 2 且不删除。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.12` → `0.3.13`。
- 文档：设计/复核文档及 README 等指标同步。

### 决策

1. **复用 `session::prune(keep, None)`**：CLI 调用没有当前交互会话可保护；活跃会话由 `Log::lock` 忙碌跳过保护。不重复实现删除规则。
2. **参数同 REPL**：`KEEP` 仅接受单个 `0..=100000` 的十进制非负整数，否则 `USAGE` 退出码 2，不删除任何文件。
3. **输出同 REPL**：stdout 一行 `Removed N sessions (kept K, skipped S busy)`（`print_safe`/`println`），错误经现有 `repl::start` 错误路径打印到 stderr 并退出码 2。
4. **不新增自动清理**：仍为显式手动命令；CLI 不等待 TTY、不读 stdin。

### 风险

1. **误删**：`KEEP=0` 会删除当前目录所有非忙碌有效会话；与 REPL 相同边界、不可恢复，文档明确。
2. **当前会话不存在保护**：CLI 无法知道哪个日志是用户「当前」会话；但若该会话正被交互进程持有锁会被 `skipped busy`；已退出会话按时间排序，最近一个由 `KEEP>=1` 保留。
3. **参数错误**：拒绝负号/空白/超出范围；`rcc sessions prune` 缺参走 USAGE。
4. **帮助文案**：需同步 `USAGE`，避免“只支持列出”的旧说明。

### 验收口径

- 创建 3 个会话后 `rcc sessions prune 1` 退出码 0，stdout 含 `Removed 2 sessions (kept 1, skipped 0 busy)`，只剩最新日志。
- `rcc sessions prune x` / `rcc sessions prune 100001` / `rcc sessions prune` 退出码 2，stderr 含 `rcc sessions prune KEEP`，不删除任何日志。
- 既有 REPL `/sessions prune`、导出、保存/恢复测试全部回归通过。
- `verify.py` Debug/Release、`coverage.py`、版本 `0.3.13`、真实模型未重跑（本机无 key）按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/repl.rs`：`start`（177）在参数解析前先匹配 `args.first() == "sessions"`：
  - `["sessions"]` → 既有 `sessions()` 列表输出；
  - `["sessions", "prune", keep]` → `keep.parse::<usize>().ok().filter(|k| *k <= 100_000)`，`None` 返回 `USAGE`；`Some(k)` 调 `session::prune(k, None)`，成功 `print_safe` 输出 `Removed {removed} sessions (kept {kept}, skipped {skipped} busy)` 并返回 0，错误返回静态错误（`repl::start` 错误路径打印到 stderr 退出码 2）；
  - 其它以 `sessions` 开头的参数返回 `USAGE`。
  - 未改动交互 REPL 的 `/sessions prune` 分支（565 起）、`session::prune` 删除逻辑、`Session` 存储/导出/恢复路径。
- `src/main.rs`：`USAGE`（439-440）增加 `rcc sessions prune KEEP` 及 `KEEP 0..=100000, busy sessions skipped` 说明。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测 + 11 离线集成 = 119**，Python 各 **214（+1，session 46）**，合计 **333**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8209/8863 = 92.62%**（`0.3.12` 为 8196/8849 = 92.62%；`repl.rs` 519 行/66 未覆盖=87.28%，`main.rs` 417 行/28 未覆盖=93.29%）；Release `rcc 0.3.13` **10,727,936 字节（10.23 MB）**，较 `0.3.12` 10,695,168 字节 +32,768 字节（+0.31%）。
- **回归明细**：
  - `test_sessions_prune_cli`（`tests/session.py`）：创建 `old-a`/`old-b`/`new-c` 三个会话后非交互执行 `rcc sessions prune 1`，stdout 含 `Removed 2 sessions (kept 1, skipped 0 busy)`，日志只剩 1 个；随后 `rcc sessions` 输出含 `\t1\tnew-c` 且不含 `old-a`；`rcc sessions prune`、`rcc sessions prune x`、`rcc sessions prune 100001` 均退出码 2、stderr 含 `rcc sessions prune KEEP`，日志数仍为 1。
  - 既有 `test_sessions_prune_keeps_newest_and_protects_current`、`test_sessions_prune_skips_busy_session`、导出/保存/恢复等 session 测试全部通过；`sessions` 列表行为未变。
- **验收对照**：CLI 非交互清理复用同一 `session::prune` 语义；非法参数退出码 2 且不删除；活跃会话锁忙跳过由既有 `prune` 测试与 `Log::lock` 保证；USAGE 文案同步。

## 非阻塞观察

1. **无人值守 `KEEP=0`**：CLI 的 `KEEP=0` 会删除当前目录所有非忙碌有效会话且不可恢复；脚本调用者需自行确认目录与保留数；没有 `--dry-run`/确认提示。
2. **无“当前会话”概念**：CLI 不打开任何会话，`current=None`；若用户刚退出交互会话，它可能位于被删旧集合中（除非正好在 `KEEP` 保留范围内）；与 REPL `/sessions prune` 的“当前会话保护”不同。
3. **锁保护边界**：仅 `try_lock` 活跃 RCC 会话被跳过；已退出进程的会话按时间排序；非协作进程/外改仍属既有状态目录可信边界。
4. **退出码语义**：参数/列表/锁/删除 IO 错误统一走 `repl::start` 的 `Err` 路径退出码 2；`Removed ...` 成功输出在 stdout，无额外 JSON/退出码区分忙碌跳过（`skipped` 计数在文案中）。
5. **`.lock` 残留/部分失败**：与 `0.3.11` 相同，不删除 `.lock`，多会话删除中途 IO 错误不回滚已删部分。

## 结论

**通过，可提交。** `0.3.13` 把已有 `/sessions prune KEEP` 清理逻辑暴露为 `rcc sessions prune KEEP` 非交互子命令：参数校验与输出复用同一语义，复用 `session::prune(keep, None)`，不改交互 REPL 与存储/锁逻辑。Rust 119（108 单测 + 11 离线集成）+ Python 214 = 333 测试全绿，LLVM 行覆盖 92.62%，版本 `0.3.13` 纯数字递增；无 dry-run/无当前会话保护、`.lock` 残留与部分失败不回滚列为非阻塞观察。


# 39 · 会话保存重试（STORE-02 第二批）

日期：2026-12-30 · 版本：`0.2.18` · 平台：Windows x86_64 MSVC（实测）

对应 [34 · 会话保存失败的交互降级](34-session-save-fallback.md) 的后续：`0.2.13` 让存储类失败后的 `chat` 降级为内存会话继续交互，但降级后会话“退出即丢失”，用户在存储恢复后没有办法把内存中的问答写回磁盘。本批新增 `chat` 斜杠命令 `/save`，**由人显式发起**一次重试；成功后恢复常规落盘，失败则保持降级继续内存交互，不让重试比不重试更糟。

## 行为

- `/save` 仅在会话处于降级态（`save_failed == true`）时做事；其它情况只打印提示、不写文件：
  - 正常落盘会话：`Session is already being saved`；
  - `--no-save` 启动：`Saving is disabled by --no-save`（`--no-save` 是用户明确意图，不因 `/save` 翻转）。
- 两种降级场景走不同路径，但共享同一不变量 `pairs[..persisted]` 已完整落盘、`pairs[persisted..]` 仅在内存：
  - **A · 首次创建失败**（`Log::create` 失败，磁盘没有本会话日志）：`/save` 用 `Log::create` 新建日志，一次写入**全部**内存问答；成功后打印 `Saved N pairs to new session <id>`（新 id 一并给出，与常规首次落盘的 `Session: <id>` 作用相同）。
  - **B · 续写失败**（`log.record` 失败，磁盘已有前缀）：`/save` 对原日志逐条追加**未落盘**的 `pairs[persisted..]`；成功后打印 `Saved N pairs to session <id>`。
- 重试成功后 `save_failed = false`、`persisted == pairs.len()`、内存计量归零，后续问答恢复常规落盘。
- 重试失败（存储仍不可用，或原日志已被外部改动）时：
  - 已成功追加的部分保留在磁盘并推进 `persisted`，**不回滚**；
  - 保持降级态，按剩余未落盘问答重算内存计量；
  - 打印一次 `Warning: session save failed again (<原因>); <已写> of <待写> pairs saved, still in memory`；进程继续，不改变退出码（与其它交互命令一致）。
- 批量追加中途失败与 `Log::record` 单条失败语义一致：存储类与完整性类原因都只导致“本次重试失败”，不抛出进程级错误。

## 与 0.2.13 的差异

- `0.2.13` 在续写失败时执行 `self.log = None`，会话 id、锁与 `observed`/`committed` 字节一并丢失，无法再对原日志续写。本批改为**保留 `Log`、只置 `save_failed`**：
  - `remember_with_meta` 的落盘分支由 `save && !save_failed` 守卫，保留 `Log` 不会触发 [38 复核 · 风险 2](review/38-session-save-fallback.md) 所述的“新建只含后续问答的会话”；
  - 锁句柄随 `Log` 保留到进程退出，降级期间其它 `rcc --resume` 仍得到 `Session busy`，与常规会话一致；
  - `Session::id()` 在降级期间仍返回原 id，`/resume <原 id>` 正确显示 `Current session`。
- `Log::create` 签名从单条 `&Pair` 改为切片 `&[Pair]`，空切片拒绝（避免产生只有 meta 的无效日志）；常规路径传 `slice::from_ref`。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/session.rs` | `Pair::memory_cost`；`Session.persisted` 字段；`load` 置为 `pairs.len()`；`remember_with_meta` 成功落盘后推进 | 64、91、308、422、483 |
| `src/session.rs` | 续写失败不再 `log = None`；`Log::create(identity, &[Pair])` 空切片拒绝 | 448、189 |
| `src/session.rs` | `degraded()` / `pending()` / `memory_cost()`；`retry_save`：A/B 两路径、部分成功推进、失败保持降级 | 490–505 |
| `src/repl.rs` | `/save` 分支（`--no-save` 与非降级只提示）；`HELP` 文案 | 336、12 |
| `tests/session.py` | `recover_after_warning` 同步降级警告后解除阻塞；场景 A/B 端到端与两个提示分支 | `test_save_retry_*`、`test_save_without_failure_is_a_no_op` |
| `src/session.rs` tests | 隔离子进程内覆盖 A/B/C/D 与空切片 | `save_retry_contract` |

## 测试与验收

- Rust 单测（隔离子进程，`HOME`/`LOCALAPPDATA` 指向临时目录）：
  - 场景 A：阻塞会话目录使 `Log::create` 失败 → 两问降级 → 解除阻塞 → `retry_save` 返回 `(true, 2)`，日志 3 行（meta + 2 pair），`degraded() == false`，`persisted == 2`；再次 `remember` 常规落盘为第 4 行；
  - 场景 B：先常规落盘 1 问，再阻塞目录 → 第 2 问降级且 `log` 仍为 `Some` → 解除阻塞 → `retry_save` 返回 `(false, 1)`，日志 3 行且首行与降级前字节一致；
  - 重试仍失败：保持降级、`persisted` 不变、返回原因为存储类文案；解除后再次重试成功；
  - 原日志被外改：降级期间向原日志追加字节后 `retry_save` 返回 `Session changed externally; reopen before continuing`，保持降级、`pending` 不变，后续 `remember` 仍只进内存、不再触碰磁盘；
  - 非降级：`retry_save` 返回 `(false, 0)` 且不触碰磁盘；
  - `Log::create` 空切片返回 `Invalid or damaged session`。
- Python `tests/session.py` 新增 3 项（`Popen` + `stderr.readline()` 同步降级警告后解除阻塞，参考 `test_concurrent_writer`）：
  - `test_save_retry_creates_log_after_storage_recovers`（场景 A）：stderr 恰好 1 次 `session save failed` 警告、随后 `Saved 2 pairs to new session <id>`，无 `save failed again`，退出码 0，三问均输出，日志 4 行，第 3 问常规落盘，恢复后的 `--resume` 能读到全部 3 问；
  - `test_save_retry_appends_after_storage_recovers`（场景 B）：降级前日志字节为前缀不变，`/save` 后 4 行，`Saved 1 pairs to session <id>`，第 3 问常规落盘；
  - `test_save_without_failure_is_a_no_op`：正常落盘会话 `/save` 打印 `Session is already being saved`、无 `Saved`、日志不多不少；`--no-save` 会话 `/save` 打印 `Saving is disabled by --no-save` 且不产生新日志文件。
- 全量：Rust **93**（82 单测 + 11 离线集成）+ Python **191** = **284** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 191 项 Python）；LLVM 行覆盖 **6848/7418 = 92.32%**（门限 85%，未设 `RCC_COVERAGE_PTY`）；`/save` 分支三个可达条件均命中。Release `rcc 0.2.18`，10,281,472 字节（9.81 MB）。

## 已知边界（STORE-02 剩余）

- `/save` 只重试写回**原路径**；不支持“保存到替代路径/导出文件”。目录持续不可用时用户仍只能 `/clear` 或退出。`0.3.10` 新增 `/export PATH` 可把当前内存问答只读导出为 Markdown 新文件（[51](51-session-export.md)），但不把会话日志保存到替代路径、不支持恢复该导出。`0.3.11` 新增 `/sessions prune KEEP` 可手动清理当前目录旧会话（[52](52-session-prune.md)），不涉及降级内存会话的替代路径保存。
- 重试沿用 `Log::record` 的外改检测：若降级期间原日志被外部改动（含 `append` 回滚失败留下的尾行），重试以 `Session changed externally*` 原因失败且**后续重试也会一直失败**，需按 [25](25-session-metadata.md) 的尾行修复规则在重新打开后处理。
- 不处理检查点（`checkpoints`）写入失败；检查点 IO 错误仍原样返回。
- 旧版本超过 16 MiB/100,000 对日志的迁移、自动过期/清理、压缩归档仍未实现。
- `--no-save` 会话与 `-p` 单次模式没有 `/save`。

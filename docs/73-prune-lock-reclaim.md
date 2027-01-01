# 73 · 会话清理回收 `.lock` 侧车（STORE-02）

日期：2027-01-01 · 版本：`0.3.32` · 平台：Windows x86_64 MSVC（本地实测）

[52](52-session-prune.md) 起 `/sessions prune KEEP` 与 `rcc sessions prune KEEP` 一直只删 `<id>.jsonl`，而每个会话在创建时就多了一个 `<id>.lock` 侧车——删掉会话之后侧车原地不动，OPEN-ITEMS 的 STORE-02 从第二批一直把"`.lock` 残留回收"列在剩余项里。本批收掉这一条：清理会话时把它的侧车一并删掉，并顺手回收"没有对应日志"的侧车。不改锁语义、不加依赖。

## 行为

- **删除会话时连带侧车**：`prune_mode` 成功删掉 `<id>.jsonl` 后，用同一个 id 删 `<id>.lock`。此时该侧车正被清理者自己持有排他锁，所以顺序是"先试着删（Windows 允不许删打开中的文件就失败）→ 关句柄 → 失败再删一次"，两步都是 best-effort：侧车删不掉不影响"会话已删除"的结果与计数。
- **回收无主侧车**：真实清理（非 `--dry-run`）的最后一步扫描会话目录，把"有 `<id>.lock` 但没有 `<id>.jsonl`"的侧车删掉——这正是"删日志与删侧车之间被强杀"和"旧版本 prune 留下的"两种残留形态。
  - 名字必须是合法的会话 id（`s-` + 16 位字母数字）才处理，其它 `.lock` 一律不碰。
  - 每条残留先 `try_lock`：拿不到锁说明另一个 rcc 正在用这个 id 建会话（它先上锁、再把临时文件 `keep()` 成 `<id>.jsonl`），跳过、不打断。
- **`--dry-run` 什么都不动**：预览只统计会话，不删日志、不删侧车、不做回收。
- 输出文案不变：仍是 `Removed N sessions (kept K, skipped S busy)` / `Would remove N sessions (...)`；`skipped` 只统计忙碌会话，回收侧车不计数、不打印。
- 锁语义不变：`Log::lock` 仍是 `<id>.lock` 上的 `try_lock`，只是路径构造改由新的 `lock_path(id)` 统一（与 `dir_path(id)` 对称，同样校验 id）。

## 实测事实

Windows 本机（`cargo test --locked` / `python -m unittest tests/session.py`）：

| 问题 | 结果 |
|---|---|
| 3 个会话各带一个 `.lock` | 断言 `(日志数, 侧车数) = (3, 3)` |
| `prune_dry_run(1)` | 返回 `(2, 1, 0)`，日志与侧车仍是 `(3, 3)`——预览不动文件 |
| `prune(1)` | 返回 `(2, 1, 0)`，`(日志数, 侧车数) = (1, 1)`，被保留会话的侧车仍在 |
| 无主侧车 `s-0000000000000000.lock` | 下一次 `prune(1)` 后消失，返回 `(0, 1, 0)`（不计数） |
| 被本进程持锁的无主侧车 `s-9999999999999999.lock` | `try_lock` 失败即跳过，文件保留 |
| 命令行端到端（`tests/session.py::test_sessions_prune_cli`） | 3 会话 `prune 1` 后 `.jsonl` 与 `.lock` 各 1；放入无主侧车后再 `prune 1` 输出 `Removed 0 sessions (kept 1, skipped 0 busy)`、无主侧车被回收、保留会话侧车仍在 |
| 交互 `/sessions prune`（既有用例） | 文案、计数、当前会话保护与 `try_lock` 跳过忙碌会话全部不变 |

## 为什么不是别的做法

- **只删日志、靠"下次创建时覆盖"**：残留侧车不会被覆盖（id 是随机的），于是每清理一次就多一个零字节文件，目录越用越脏——这正是原状态。
- **删侧车前不持锁、直接 `remove_file`**：会与"另一个 rcc 正在创建该 id"竞争，可能删掉别人刚上的锁文件，两个进程随后都以为自己持有锁。先 `try_lock` 才能把"有人正在用"和"没人用"分开。
- **先删侧车再删日志**：日志删除失败时会留下一个"没有锁的会话"，比残留侧车更糟（后续 `Log::lock` 会重新建锁，等于白删）。
- **无主侧车在 `list()` 里回收**：`list()` 是只读查询，被 `/sessions`、`/resume` 与清理预览共用；在查询里删文件会让"只看一眼"也产生副作用。
- **把回收计数并进输出文案**：会改掉 `Removed N sessions (kept K, skipped S busy)` 这个既有契约，多个用例、README 与历史文档都引用了它；收益只是多一个数字，不值得破坏。
- **给 `.lock` 加创建时间做过期判定**：多一份元数据要维护，且"多久算过期"没有正确答案；`try_lock` + "没有日志"已经是充分条件。

## 实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/session.rs` | 新增 `lock_path(id)`（与 `dir_path` 对称、校验 id）；`Log::lock` 改用它；`prune_mode` 删除日志后连带删侧车（先试、关句柄、失败重试）；新增 `reclaim_orphan_locks()`（合法 id + 无日志 + `try_lock` 成功才删），仅在非 dry-run 时调用；单测 `prune_reclaims_lock_sidecars` |
| `src/main.rs` | USAGE 的 `sessions prune` 一句补"侧车随会话删除、无主侧车被回收" |
| `src/repl.rs` | `/help` 的 `/sessions prune` 一行补侧车说明 |
| `tests/session.py` | `test_sessions_prune_cli` 增加侧车计数断言与无主侧车回收断言 |

## 测试与验收

- Rust 单测 **121**（+1：`prune_reclaims_lock_sidecars`，用与 `isolated_resume_contract` 相同的子进程隔离跑，`HOME` / `LOCALAPPDATA` 与 cwd 都指向临时目录）；离线集成 **11**（不变）。
- Python **226**（数量不变；`session.py` 仍是 48 项，新增断言加在既有用例里）。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`python -m unittest discover -s tests -p session.py` 全绿。覆盖率与全量端到端见批次复核 [76](review/76-prune-lock-reclaim.md)。

## 已知边界（仍属 STORE-02 后续）

- **无主侧车只在清理时回收**：只看 `/sessions` 或 `--resume` 不会动它；不跑清理就一直留着（零字节，无害）。
- **删侧车是 best-effort**：Windows 上如果侧车被另一个进程以不允许删除的共享模式打开，两步都失败，侧车留下，下次清理再试。
- **解锁与删除之间仍有窗口**：删掉日志、关掉句柄之后，另一个 rcc 若恰好用同一 id 建会话（id 随机，实践上不会发生）可能被误删锁文件；受影响的只是"锁文件被提前删掉"，不会误删会话数据。
- **只处理合法 id**：`s-` + 16 位字母数字之外的 `.lock` 一律不碰；手工改名或损坏的文件不会被当成残留清掉。
- **不做自动过期**：STORE-02 的"按时间自动清理 / 归档压缩"仍未做，本批只回收侧车。

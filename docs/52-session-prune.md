# 52 · 会话清理 `/sessions prune`（STORE-02 第二批）

> 后续变更（`0.3.13`）：CLI `rcc sessions prune KEEP`；`0.3.18`：`rcc sessions prune KEEP --dry-run` 计数预览；`0.3.19`：交互 `/sessions prune KEEP --dry-run` 计数预览（默认仍直接删除）。见 [54](54-sessions-prune-cli.md)、[59](59-sessions-prune-dry-run.md)、[60](60-interactive-prune-dry-run.md)；`0.3.46`：CLI 与交互新增 `--older-than DAYS`（1..=36500）按最后一条记录时间过滤，见 [87](87-session-prune-older-than.md)。

日期：2026-12-31 · 版本：`0.3.11` · 平台：Windows x86_64 MSVC（实测）

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **STORE-02** 剩余项“自动清理/清理策略”。此前会话只自动写入、无清理入口；本批新增显式 REPL 命令 `/sessions prune KEEP`，手动清理当前目录最旧会话。**不引入自动过期/自动删除。**

## 行为

- 语法：`/sessions prune KEEP`，`KEEP` 为 `0..=100000` 的十进制非负整数；缺参、非数字、超过上限均打印：
  `Usage: /sessions prune KEEP (0..=100000)`，不删除任何文件。
- 范围：只处理 `session::list()` 返回的**当前工作目录**有效会话（已有 meta/id/内容校验；最近优先排序）。其它目录会话、损坏/无法校验的 `.jsonl`、检查点目录、`.lock` 文件都不动。
- 删除规则：
  - 保留最近的 `KEEP` 个；`KEEP=0` 表示除当前会话外全部删除。
  - **当前会话始终保留**：即使 `KEEP=0` 或当前会话排序落在保留范围外也不删除。
  - 对每个待删会话先 `Log::lock(id)`（`try_lock`）：拿到锁后删除 `{id}.jsonl`；锁忙（`"Session busy"`）跳过并计入 `skipped busy`；其它锁/删除 IO 错误返回静态错误并中止（已删部分不回滚）。
  - 不删除 `.lock` 文件（删除 `.jsonl` 时仍持有锁句柄；保留空锁文件不影响后续）。
- 输出：
  `Removed {removed} sessions (kept {kept}, skipped {skipped} busy)`
  其中 `kept = 列表可见总数 - removed`（包含因忙碌跳过的会话）；经 `print_safe` 输出。
- `/help` 增加 `/sessions prune KEEP` 说明；命令总数仍为 17（`/sessions` 子命令扩展）。

## 为什么不是别的做法

- **不自动清理/不设过期**：会话是用户历史与 `--resume` 依据，自动删除风险高；先提供显式手动入口，自动过期/压缩归档留待后续单独批次设计。
- **不按全局会话清理**：不同项目目录的会话互不展示，按 `list()` 的当前目录过滤范围清理更符合 `/sessions` 语义，避免误删其他项目。
- **删除前拿会话锁**：`Log::lock` 是 RCC 已有会话互斥机制；`try_lock` 失败说明有活跃会话（或别的进程正持有），跳过而不是强删，避免打断正在写入的会话。
- **不删 `.lock`**：Windows 上打开中的锁文件无法删除；Unix 上提前 unlink 会让并发进程锁到不同 inode。保留空锁文件最简单安全。
- **不确认交互**：`prune` 是显式命令且需给 `KEEP`；再弹确认会破坏脚本化 REPL 测试与批处理；危险边界通过文档/帮助与当前会话保护说明。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/session.rs` | 新增 `pub fn prune(keep, current)`：当前目录有效会话列表 → 跳过保留项/当前 id → 持锁删除 `.jsonl`；返回 `(removed, kept, skipped_busy)` | `session::prune`(374) |
| `src/repl.rs` | `/sessions prune KEEP` 参数解析与范围校验、当前 id 保护、输出；`HELP` 文案 | `/sessions prune` 分支(540) |
| `tests/session.py` | 参数用法、保留最新、`KEEP=0` 保护当前会话、忙碌跳过与解锁重试 | `test_sessions_prune_keeps_newest_and_protects_current`、`test_sessions_prune_skips_busy_session` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.10` → `0.3.11`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Python 新增 2 项（`tests/session.py`，session 共 45 项）：
  - `test_sessions_prune_keeps_newest_and_protects_current`：`/sessions prune`、`/sessions prune x`、`/sessions prune 100001` 均输出 `Usage: /sessions prune KEEP (0..=100000)`；创建 `older-one`/`older-two`/`newest` 三个会话后 `/sessions prune 1` 输出 `Removed 2 sessions (kept 1, skipped 0 busy)`，剩 1 个日志且 `/sessions` 仅列 `newest`；随后单会话内 `current-one` + `/sessions prune 0` 输出 `Removed 1 sessions (kept 1, skipped 0 busy)`，`/sessions` 只剩 `current-one`，日志数 1。
  - `test_sessions_prune_skips_busy_session`：创建 `old-busy`/`new-kept`，Python 对最旧 `.lock` `msvcrt.locking(LK_NBLCK)` 加锁；`/sessions prune 1` 输出 `Removed 0 sessions (kept 2, skipped 1 busy)` 且两日志仍在；解锁后再 `/sessions prune 1` 输出 `Removed 1 sessions (kept 1, skipped 0 busy)`，剩 1 个日志。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **212**，合计 **331**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio9 network40 providers16 rules9 search6 session45 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8127/8778 = 92.58%**（`0.3.10` 为 8098/8746 = 92.59%；`session.rs` 736 行/32 未覆盖 = 95.65%，`repl.rs` 505 行/65 未覆盖 = 87.13%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.11`，`rcc.exe` **10,700,288 字节（10.20 MB）**（`0.3.10` 10,693,632 字节，+6,656 / +0.06%）。
- 真实模型：未运行 `accept_real.py`（凭据不入库）；最近真实记录仍为 `0.3.2` 的 8/8。
- 全量验证波动：本批全量 `verify.py` 首跑时既有 `shell::tests::timeout_stops_blocking_command` 与 `cancel_stops_blocking_command` 因机器负载触发 `elapsed < 4s` 断言失败；单独重跑 `shell::tests` 4/4 通过，随后完整 `verify.py` 与 `coverage.py` 全绿。本批未改动 `shell.rs` 或 shell 测试。

## 已知边界（STORE-02 残留）

- **不可恢复删除**：`prune` 直接 `remove_file`，无回收站/确认/归档；`KEEP=0` 会删除当前目录除当前会话外所有有效会话，使用前应 `/export` 或备份。
- **仅手动**：不自动清理/过期/压缩归档。
- **`.lock` 残留**：不删除空 `.lock` 文件，长期可能积累，需手动清理或后续安全回收。
- **部分失败不回滚**：多会话删除中途 IO 错误时已删部分不恢复，返回错误（不输出部分计数）。
- **竞态与范围**：`list()` 与 `Log::lock()` 之间目标可能被外改；拿到锁后 `NotFound` 静默跳过但 kept 仍按 `total - removed` 计算；非协作进程可绕过 `try_lock`。只覆盖当前目录可校验的有效会话，损坏/旧格式文件不显示也不删除。
- STORE-02 其余项（旧超限日志迁移工具、自动过期/压缩归档、保存到替代路径并恢复、导出格式可回导/流式写出、外改后重试恢复、部分保存尾行策略、检查点写失败策略）仍未实现。

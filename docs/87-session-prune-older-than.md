# 87 · 会话按龄清理 `--older-than DAYS`（STORE-02）

日期：2027-01-02 · 版本：`0.3.46` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · STORE-02](OPEN-ITEMS.md)（“自动过期/清理/压缩归档”中的按龄手动清理部分）。本批为 `rcc sessions prune` 与交互 `/sessions prune` 增加可选年龄条件 `--older-than DAYS`，按会话最后一条记录的时间进一步过滤；仍保留最新 `KEEP` 个与当前会话，不引入自动过期或压缩归档。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | 既有 `prune KEEP` 只按数量保留最近会话 | 想只清掉长期未用的旧会话、保留全部近期会话时没有入口；按数量保留要么多删近期会话，要么得逐目录手删 |
| 2 | `0.3.45` 的 CLI 与交互清理只接受 `KEEP [--dry-run]` | 新条件若在两个入口各写一份解析，容易出现参数顺序、范围与用法文案漂移 |
| 3 | 按龄边界（最后一条记录时间、恰好等于 DAYS、未来时间、KEEP 与当前会话）不明确 | 可能误删近期或当前会话，或把本应保留的近期会话删掉 |
| 4 | 非法 DAYS 若不在清理前拒绝 | 可能已删除部分会话后才发现参数错误 |

## 二、行为

1. 语法扩展为 `rcc sessions prune KEEP [--dry-run] [--older-than DAYS]` 与 `/sessions prune KEEP [--dry-run] [--older-than DAYS]`。`KEEP` 仍是第一个 token（`0..=100000`），其后的 `--dry-run` 与 `--older-than DAYS` 可任意顺序、至多各一次；未知参数、重复 flag、缺失/多余 token 一律拒绝（CLI 退出码 2；交互打印用法），不删除任何文件。
2. `DAYS` 为十进制整数，取值 `1..=36_500`；`0`、`36501`、负数、非数字、空串与缺失值均被拒绝。
3. 年龄按会话最后一条记录对的时间戳 `at`（毫秒）计算：`cutoff = now.saturating_sub(DAYS.saturating_mul(86_400_000))`；只有 `at < cutoff`（严格早于 cutoff）的会话才进入候选。恰好等于 cutoff 或时间在未来的会话保留。`DAYS` 是固定 24 小时周期，不按日历天/时区。
4. 选择顺序沿用 `prune_mode`：先按最近优先跳过最新 `KEEP` 个，再跳过当前会话（交互用 current id；CLI 传 `None`），再跳过不满足 `at < cutoff` 的会话；其余候选逐个 `try_lock`，忙碌跳过并计入 `skipped busy`；`removed` 为删除/将删除数，`kept = 总数 - removed`，`skipped` 只统计忙碌会话。
5. 真实清理对成功删除的会话按既有行为连带删除 `<id>.lock` 侧车，并在末尾回收无日志的合法 id 侧车；`--dry-run` 只做计数与锁探测，不删任何文件、不回收侧车；不删检查点、其它目录或损坏会话。
6. 输出与既有完全一致：真实为 `Removed N sessions (kept K, skipped S busy)`，预览为 `Would remove N sessions (...)`。不传 `--older-than` 时行为与 0.3.45 相同（无年龄过滤）。
7. 实现上新增 `session::prune_older(keep, current, days, dry_run)`，与 `prune`/`prune_dry_run` 共用带 `cutoff: Option<u64>` 的 `prune_mode`；CLI 与交互共用 `repl::parse_prune` 与 `repl::print_prune`。
8. `/help`、交互用法行与 `USAGE` 同步新语法与 DAYS 范围。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo test --locked` | 141 个单测 + 11 个离线集成全部通过（0.3.45 为 140 + 11） |
| `python scripts/verify.py` | Python 12 个文件 242 项（`session` 50，较 0.3.45 的 241 增加 1 条 e2e）；Debug 与 Release 两轮均 `Ran 242 tests ... OK`（30.066s / 29.370s） |
| `python scripts/coverage.py` | 门禁通过：`10214/10965 lines; required 85.0%`（93.15%；0.3.45 为 10110/10867 = 93.03%） |
| Release | `rcc --version` 输出 `rcc 0.3.46`；`target/release/rcc.exe` 10,800,128 字节（10.30 MiB） |
| Rust 单测 `prune_older_respects_age_cutoff_and_keep` | 隔离目录建 4 个会话并把最后一条记录 `at` 改写为 0/2/4/10 天前：`prune_older(0, Some(&ids[3]), 3, true)` 得 `(1,3,0)` 保护当前会话；dry-run keep1 得 `(2,2,0)` 且仍 4 个；实际 keep3、older3 得 `(1,3,0)` 剩 3 个（4 天前的 third 被 KEEP 保护）；实际 keep1、older3 得 `(1,2,0)` 剩 2 个（2 天前的 second 因年龄保留）；实际 keep0、older1 得 `(1,1,0)` 只剩 newest |
| e2e `tests/session.py::test_sessions_prune_older_than_days` | 预置 newest/second/third/oldest（年龄 0/2/4/10 天）：CLI `prune 1 --dry-run --older-than 3` 输出 `Would remove 2 sessions (kept 2, skipped 0 busy)`；`prune 3 --older-than 3 --dry-run` 输出 `Would remove 1 sessions (kept 3, skipped 0 busy)`；`--older-than` 为 `0`/`36501`/`x`、缺值、多余 token 与重复 `--dry-run` 均退出码 2 且 stderr 含 `rcc sessions prune KEEP`、仍 4 个文件；实际 `prune 3 --older-than 3` 输出 `Removed 1 sessions (kept 3, skipped 0 busy)`（删 oldest，third 由 keep 保留）；实际 `prune 1 --older-than 3` 输出 `Removed 1 sessions (kept 2, skipped 0 busy)`（删 third，second 按龄保留）；交互 `/sessions prune 0 --older-than 1 --dry-run` 输出 `Would remove 1 sessions (kept 1, skipped 0 busy)`、`--older-than 4 --dry-run` 输出 `Would remove 0 sessions (kept 2, skipped 0 busy)`、`--older-than 0` 与重复 `--dry-run` 打印 `Usage: /sessions prune KEEP`；实际交互 `--older-than 1` 输出 `Removed 1 sessions (kept 1, skipped 0 busy)`，只剩 newest；文件数 4→3→2→1 |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.46`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined |

## 四、为什么不是别的做法

- **显式按龄条件而非自动过期**：会话是用户历史与 `--resume` 的依据，自动删除风险高；`0.3.11` 已确定不引入自动过期，本批只给手动清理加过滤条件，仍由用户显式执行或 `--dry-run` 预览。
- **年龄与 KEEP 是两个独立的 AND 条件**：`KEEP` 继续表示“最近多少个一定保留”，`--older-than` 只缩小后续候选范围；两者都满足才会删除。若把 DAYS 改写进 KEEP 排序或只用年龄，会破坏既有按数量保留的语义。
- **以最后一条记录的 `at` 严格小于 cutoff 为准**：最后一条记录代表会话最近一次活动；严格小于保证“恰好 DAYS 天”不会被删，未来时间戳因时钟回拨/漂移而保留，避免误删；使用 `saturating_mul`/`saturating_sub` 不让极端 DAYS 溢出。
- **CLI 与交互共用 `parse_prune`/`print_prune`，年龄共用 `prune_mode`**：两个入口的语法、非法参数拒绝、计数输出与 dry-run/真实清理行为保持单一实现，避免再次出现 0.3.43 那样入口间不一致的问题。
- **默认不带 `--older-than` 保持零行为变化**：`prune` 与 `prune_dry_run` 的公开签名不变，内部传 `cutoff=None`，既有脚本与测试无需修改；新行为通过新函数 `prune_older` 进入。
- **不提供确认、不做压缩归档**：与既有 `prune` 一致，破坏性通过显式参数与 `--dry-run` 控制；压缩归档需要独立设计与依赖，保留在 STORE-02 剩余项中。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/session.rs:389` | `pub fn prune_older(keep: usize, current: Option<&str>, days: u64, dry_run: bool) -> Result<(usize, usize, usize)>`：计算 cutoff 后转调 `prune_mode(..., Some(cutoff))` |
| `src/session.rs:399` | `fn prune_mode(keep: usize, current: Option<&str>, dry_run: bool, cutoff: Option<u64>)`：增加 `cutoff` 参数与候选跳过条件 `cutoff.is_some_and(|cutoff| entry.0 >= cutoff)`；`prune`（:380）与 `prune_dry_run`（:384）传 `None` |
| `src/repl.rs:31` | `fn parse_prune<'a>(args: impl Iterator<Item = &'a str>) -> Option<PruneArgs>`：首 token KEEP；`--dry-run` / `--older-than DAYS` 任意顺序、至多一次；拒绝重复/未知/缺失/多余 token；DAYS `1..=36_500` |
| `src/repl.rs:60` | `fn print_prune(keep, dry_run, older_than, current) -> Result<()>`：有年龄条件走 `prune_older`，否则 dry-run/prune；统一输出动词与计数 |
| `src/repl.rs:83` | `fn prune_cli(keep: &str, flags: &[String]) -> Result<u8>`：CLI 入口，非法解析返回 `USAGE`，成功打印计数返回 0 |
| `src/repl.rs:622` | 交互用法与 `/help`：`Usage: /sessions prune KEEP (0..=100000) [--dry-run] [--older-than DAYS (1..=36500)]`；交互分派仍保护当前会话（非 `(new)`） |
| `src/main.rs:440` | `USAGE` 新语法与 `--older-than DAYS`（1..=36500）严格更旧、保留 KEEP 与当前会话的说明 |
| `src/session.rs:1106` | 单测 `prune_older_respects_age_cutoff_and_keep`：当前会话保护、dry-run、KEEP 与年龄两种过滤同时生效 |
| `tests/session.py:236` | e2e `test_sessions_prune_older_than_days`：CLI/交互、dry-run/真实、非法值与文件计数 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.45` → `0.3.46`（`Cargo.lock:902`）；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 141、离线集成 11。
- `python scripts/verify.py` 退出 0：Python 全部 12 个文件 242 项，Debug 与 Release 两轮均通过。
- `python scripts/coverage.py` 通过门禁（85%），本批结果为 10214/10965 = 93.15%。
- CLI 与交互均支持 `KEEP` 后任意顺序的 `--dry-run` 与 `--older-than DAYS`；`DAYS` 仅接受 `1..=36500`，非法参数在删除前拒绝（CLI 退出码 2、交互打印用法）。
- 仅最后一条记录 `at < now - DAYS × 86_400_000` 的候选会被删除；恰好等于 cutoff、未来时间、最新 KEEP 个与当前会话均保留；忙碌候选跳过。
- `--dry-run` 只输出 `Would remove ...` 计数且不删除日志或侧车；不传 `--older-than` 时既有行为不变。

## 七、已知边界

- 只实现手动按龄过滤，不引入自动过期、计划任务清理或压缩归档；`OPEN-ITEMS · STORE-02` 中这些剩余项仍开放。
- 年龄以会话日志中最后一条记录对的 `at` 与当前系统时钟计算，`DAYS` 为固定 24 小时周期；系统时钟调整会改变 cutoff，未来时间戳保留而不删除。
- 位于最新 `KEEP` 个或当前会话中的会话即使早于 `DAYS` 也不会删除；`DAYS` 只缩小范围，不解除既有保护。
- `--dry-run` 与既有清理一致会对候选执行 `try_lock`（可能触碰/创建 `.lock` 文件）；预览是当时快照，之后的清理结果以真实执行为准。
- 删除不可恢复，无回收站/确认；多会话删除中途 IO 错误不回滚已删部分；`list()` 与 `Lock::try_lock` 之间仍可能被外部非协作进程改动。
- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 依赖同一份 Rust 单元测试与跨平台 Python 套件，本机未原生运行。

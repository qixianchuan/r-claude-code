# 62 · 交互 `/sessions prune --dry-run`（STORE-02 第六批）

日期：2026-12-31 · 版本：`0.3.19` · 平台：Windows x86_64 MSVC

`0.3.18` 给非交互 `rcc sessions prune KEEP --dry-run` 加了计数预览，但交互 `/sessions prune KEEP` 仍只有直接删除。本批补齐交互侧：`/sessions prune KEEP --dry-run` 预览将删除/保留/跳过的数量，复用 `session::prune_dry_run` 与当前会话保护，不删除 `.jsonl`。

## 改前评审

### 范围

- `src/repl.rs`：`/sessions prune` 解析支持 `[KEEP, "--dry-run"]`；`--dry-run` 时调用 `session::prune_dry_run(k, protect)` 并输出 `Would remove N sessions (kept K, skipped S busy)`；真实清理仍调用 `session::prune(k, protect)`；`protect = current.id()` 逻辑两种模式共用。非法参数（缺参、非数字、超上限、未知 flag、`--dry-run` 在 KEEP 前）输出 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`。
- `tests/session.py`：新增交互 dry-run 测试：3 会话保留 1 时输出 `Would remove 2 sessions (kept 1, skipped 0 busy)` 且文件仍 3 个；带当前会话保护时 `/sessions prune 0 --dry-run` 只计入旧会话、当前会话保留；未知 flag 走 Usage；真实清理仍删除。
- `Cargo.toml` / `Cargo.lock`：`0.3.18` → `0.3.19`。
- 文档：新增设计/复核，同步 README、`docs/52-session-prune.md`、`docs/59-sessions-prune-dry-run.md`、OPEN-ITEMS、路线图、验收与源码导读。

### 决策

1. **复用 `session::prune_dry_run`**：不在 REPL 复制计数逻辑；`protect` 仍由当前会话 id 决定（`(new)` 视为无当前会话），保证预览与真实清理保护口径一致。
2. **Usage 兼容旧前缀**：错误提示为 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`，保留既有 `Usage: /sessions prune KEEP (0..=100000)` 子串，避免破坏已有文档/测试断言。
3. **仅加 `--dry-run`，不加交互确认**：默认仍是显式直接删除；交互确认/自动过期不在本批范围。

### 风险

1. **快照语义**：与 CLI 相同，预览后到真实执行之间会话状态可能变化。
2. **`try_lock` 副作用**：预览仍对候选取锁探测忙碌，可能触碰/创建 `.lock` 文件，不删 `.jsonl`。
3. **参数顺序**：只接受 `KEEP --dry-run`；`--dry-run KEEP` 与 `/sessions prune --dry-run` 输出 Usage。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；新增交互 dry-run Python 测试；Rust 119 + Python 217 = **336**（以实际为准）。
- `coverage.py`、Release 体积与版本 `0.3.19` 实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `a5775914`（`0.3.18`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| 参数解析 | `/sessions prune` 只接受 `[KEEP]` 与 `[KEEP, "--dry-run"]`；其余（含 `--dry-run KEEP`）走 Usage；`keep.parse::<usize>()` + `<= 100_000` 与旧逻辑一致 |
| 当前会话保护 | `protect` 解析在原位保留，dry-run/真实分支共用；`(new)` 仍不保护任何会话 |
| 复用与口径 | dry-run 调用 `session::prune_dry_run(k, protect)`，真实清理调用 `session::prune(k, protect)`；输出动词 `Would remove` / `Removed`，`kept = total - removed` 与 CLI 同口径 |
| Usage 兼容 | 文案 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]` 保留旧前缀 `Usage: /sessions prune KEEP (0..=100000)`；既有测试通过 |
| 行为与副作用 | dry-run 不删 `.jsonl`、不列 ID/标题；`try_lock` 探测忙碌沿用 `session::prune_dry_run`；默认真实删除与 `/sessions prune 0` 当前会话保护不变 |
| 编译与格式 | 首次 `verify.py` 在 clippy 处报 `flag == "--dry-run"` 的 `&str`/`str` 比较错误，改为 `*flag == "--dry-run"`；`cargo fmt` 已执行，`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量均通过 |
| 测试覆盖 | 新增 `test_sessions_prune_interactive_dry_run` 覆盖 3 会话预览不删文件、非法参数顺序 Usage、当前会话保护下 `prune 0 --dry-run` 计 3 留 1、真实清理删 3 剩 1；既有 dry-run/真实 prune/忙碌跳过测试回归通过。Rust 119 + Python 216→217 = **336**（Debug/Release 各 `Ran 217 tests ... OK`） |
| 覆盖率 | LLVM 行覆盖 **8309/8975 = 92.58%**（`0.3.18` 8302/8968 = 92.57%；+7 行覆盖、未覆盖保持 666，门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.19`；`rcc.exe` **10,762,752 字节（10.26 MB）**（`0.3.18` 10,701,824，+60,928 / +0.57%） |
| 文档同步 | 新增 `docs/60-interactive-prune-dry-run.md`；同步 `docs/52-session-prune.md`、`docs/59-sessions-prune-dry-run.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察与 CLI dry-run 相同：预览为当时快照、`try_lock` 探测可能触碰 `.lock` 文件；交互命令不提供确认提示。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 217 tests ... OK`（Debug 与 Release 两轮）；Python inventory `session: 48`、total 217。
- `coverage.py`：`Coverage gate passed: 8309/8975 lines; required 85.0%`；`TOTAL ... 8975 666 92.58%`。
- `rcc.exe --version`：`rcc 0.3.19`；`Length 10762752`。

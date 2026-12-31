# 61 · `sessions prune --dry-run`（STORE-02 第五批）

日期：2026-12-31 · 版本：`0.3.18` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **STORE-02** 剩余项“无 dry-run/确认”。`0.3.13` 的 `rcc sessions prune KEEP` 已可脚本化清理，但会立即删除；本批增加 `--dry-run` 预览：只读列出将删除/保留/跳过的数量，不删除任何文件，便于计划任务和人工先确认。

## 改前评审

### 范围

- `src/session.rs`：抽出 `prune_mode(keep, current, dry_run)`；`prune` 与新增 `pub fn prune_dry_run(keep, current)` 共用选择/加锁逻辑。dry-run 仍对候选逐个 `try_lock`（与真实清理一致地识别忙碌会话），获得锁后只计数不 `remove_file`；返回 `(would_remove, kept, skipped)` 与 `prune` 同口径。
- `src/repl.rs`：`rcc sessions prune KEEP [--dry-run]` 支持第 4 个参数 `--dry-run`，输出 `Would remove N sessions (kept K, skipped S busy)`；参数非法仍 `USAGE` 退出码 2；交互 `/sessions prune KEEP` 不变（无 dry-run 参数）。
- `src/main.rs`：`USAGE` 更新 `rcc sessions prune KEEP [--dry-run]` 及说明。
- `tests/session.py`：新增 CLI dry-run 测试——3 个会话保留 1 时输出 `Would remove 2 sessions (kept 1, skipped 0 busy)`（`kept` 与真实 prune 同口径，为清理后会剩余的数量），文件数仍 3；带忙碌锁时（锁最旧会话、保留 1 个）输出 `Would remove 1 sessions (kept 2, skipped 1 busy)` 且文件仍在；真实 prune 得到同口径 `Removed 1 sessions (kept 2, skipped 1 busy)`，释放锁后再预览/执行各移除 1 个；非法 flag 退出码 2。
- `Cargo.toml` / `Cargo.lock`：`0.3.17` → `0.3.18`。
- 文档：新增设计/复核并同步 README、OPEN-ITEMS、路线图、验收、`docs/52-session-prune.md`、`docs/54-sessions-prune-cli.md` 等。

### 决策

1. **只加 CLI dry-run，不改变交互命令与默认真实删除**：脚本可先预览再执行；`/sessions prune` 保持不变，避免破坏既有测试/行为。
2. **dry-run 与真实清理同口径**：同样跳过最近 `KEEP` 个与会话锁占用（`try_lock`）的会话，因此忙碌会话在预览中计入 `skipped`，预览数值与当下执行一致；锁释放后状态可能变化，最终以真实执行输出为准。
3. **只输出计数，不列会话 ID/标题**：沿用现有输出风格，避免标题中的控制字符/隐私进入终端；不新增输出格式，仅把 `Removed` 换为 `Would remove`。
4. **不写任何文件、不创建会话目录**：`list()` 在目录不存在时返回空列表，dry-run 同样不创建目录、不触锁文件创建以外的写入（`Log::lock` 既有行为）。

### 风险

1. **TOCTOU**：dry-run 与真实执行之间会话可能新增/删除/被占用；预览仅是当时快照，文档写明。
2. **锁探测副作用**：dry-run 对候选执行与真实清理相同的 `try_lock`（可能创建/触碰 `.lock` 文件，沿用既有实现）；不删除 `.jsonl`。
3. **参数位置固定**：`--dry-run` 只接受 `sessions prune KEEP --dry-run`；放在 `KEEP` 前或与 `/` 命令混用返回 `USAGE`，避免歧义。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；新增 Python dry-run 测试 + 既有 CLI prune 测试通过；Rust 119 + Python 216 = **335**（以实际为准）。
- `coverage.py` 门槛通过并回填实际行覆盖；Release `rcc 0.3.18` 体积回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `d4351059`（`0.3.17`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| `session::prune` 行为不变 | `prune` 委托 `prune_mode(..., false)`；选择排序、`index < keep`/当前会话保护、`Log::lock` 失败处理与 `remove_file` NotFound 容错均原样保留 |
| `prune_dry_run` 同口径 | 委托 `prune_mode(..., true)`；候选仍逐个 `try_lock` 识别忙碌并计入 `skipped`，可加锁者只计入 `removed` 不调用 `remove_file`；返回值 `(removed, total - removed, skipped)` 与真实清理结构一致 |
| CLI 参数 | 仅 `sessions prune KEEP --dry-run` 命中 dry-run 分支；`--dry-run` 在前、非法 KEEP、多余参数均走 `USAGE` 退出码 2；`USAGE` 更新但保留 `rcc sessions prune KEEP` 前缀供既有断言匹配 |
| 输出与文件 | dry-run 输出 `Would remove N sessions (kept K, skipped S busy)`，不打印 ID/标题；测试确认 3 个 `.jsonl` 预览后仍为 3 个、忙碌场景预览与真实清理结果一致 |
| 交互命令 | `/sessions prune KEEP` 未改，既有 prune 测试通过 |
| 格式与卫生 | `cargo fmt` 已执行；`verify.py` 含 `cargo fmt --check`、Debug/Release 两端 `cargo test` 与 Python 全量；无新依赖、无权限面变化 |
| 测试覆盖 | 首次新增测试误算 `kept`（把总数当剩余数）并已修正为与真实 prune 同口径 `kept = total - removed`；另修正第二处「锁释放后还剩 1 个候选」的期望。最终 Rust 119 + Python 216 = **335** 全部通过（Debug 与 Release 两轮各 `Ran 216 tests ... OK`） |
| 覆盖率 | LLVM 行覆盖 **8302/8968 = 92.57%**（`0.3.17` 8288/8954 = 92.56%；新增 14 行覆盖、未覆盖保持 666，门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock` 与 `rcc --version` 均为 `0.3.18`；`rcc.exe` **10,701,824 字节（10.21 MB）**（`0.3.17` 10,757,632，-55,808 / -0.52%） |
| 文档同步 | 新增 `docs/59-sessions-prune-dry-run.md`；同步 `docs/52-session-prune.md`、`docs/54-sessions-prune-cli.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：dry-run 与真实执行之间存在 TOCTOU（文档写明“预览为当时快照”）；dry-run 仍会对候选执行 `Log::lock` 探测，可能触碰/创建 `.lock` 文件，这是与真实清理同口径的既有副作用。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 216 tests ... OK`（Debug 与 Release 两轮）。
- `coverage.py`：`Coverage gate passed: 8302/8968 lines; required 85.0%`；`TOTAL ... 8968 666 92.57%`。
- `rcc.exe --version`：`rcc 0.3.18`；`Length 10701824`。

# 60 · 交互 `/sessions prune --dry-run`（STORE-02 第六批）

日期：2026-12-31 · 版本：`0.3.19` · 平台：Windows x86_64 MSVC

> 后续变更（`0.3.46`）：支持 `--older-than DAYS`（与 `--dry-run` 任意顺序）按最后一条记录时间过滤/预览；详见 [87](87-session-prune-older-than.md)。

`0.3.18` 给非交互 `rcc sessions prune KEEP --dry-run` 加了计数预览；交互 `/sessions prune KEEP` 仍只能直接删除。本批补齐交互侧：`/sessions prune KEEP --dry-run` 只输出将删除/保留/跳过的数量，不删除 `.jsonl`。

## 用法

```text
/sessions prune 1 --dry-run
Would remove 2 sessions (kept 1, skipped 0 busy)
/sessions prune 1
Removed 2 sessions (kept 1, skipped 0 busy)
```

- 交互命令仅接受 `KEEP --dry-run` 两参数形式；缺参、非数字、`KEEP > 100000`、未知 flag、`--dry-run` 放在 `KEEP` 前均输出 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`，不删除文件。
- 预览与真实清理共用当前会话保护：`protect = (current.id() != "(new)").then_some(current.id())`；`kept = total - removed` 与 CLI/真实清理同口径。
- 默认（不带 `--dry-run`）仍是直接删除；不引入交互确认。

## 实现

`src/repl.rs` 的 `/sessions prune` 分支：

```rust
let (keep_arg, dry_run) = match rest {
    [keep] => (Some(*keep), false),
    [keep, flag] if *flag == "--dry-run" => (Some(*keep), true),
    _ => (None, false),
};
let keep = keep_arg.and_then(|k| k.parse::<usize>().ok()).filter(|k| *k <= 100_000);
let result = if dry_run {
    session::prune_dry_run(k, protect)
} else {
    session::prune(k, protect)
};
let verb = if dry_run { "Would remove" } else { "Removed" };
```

- 复用 `session::prune_dry_run`（`0.3.18`），不在 REPL 复制计数逻辑。
- Usage 文案保留既有 `Usage: /sessions prune KEEP (0..=100000)` 子串，后接 ` [--dry-run]`，旧测试断言仍成立。
- 输出沿用 `Would remove N sessions (kept K, skipped S busy)` / `Removed ...`，只打计数不列 ID/标题。

## 边界

- 与 CLI dry-run 相同：预览是当时快照，之后会话可能新增/删除/被占用；`try_lock` 探测忙碌可能触碰/创建 `.lock` 文件，但不删除或修改 `.jsonl`。
- 仅支持参数顺序 `KEEP --dry-run`；`/sessions prune --dry-run`、`--dry-run KEEP` 输出 Usage。
- 不提供交互确认；自动过期/归档等其余 STORE-02 边界不变。

## 测试与实测

- `tests/session.py::test_sessions_prune_interactive_dry_run`：3 个会话保留 1 时 `/sessions prune 1 --dry-run` 输出 `Would remove 2 sessions (kept 1, skipped 0 busy)` 且文件仍 3 个；`/sessions prune --dry-run 1` 输出 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`；带当前会话时 `/sessions prune 0 --dry-run` 输出 `Would remove 3 sessions (kept 1, skipped 0 busy)` 且文件仍 4 个；真实 `/sessions prune 1` 删除 3 个剩 1 个。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 217 = 336**（Python inventory `session: 48`，其余不变）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8309/8975 = 92.58%**（门槛 85% 通过）。
- Release `rcc.exe` **10,762,752 字节（10.26 MB）**，`rcc --version` = `0.3.19`。
- 真实模型未重跑（验收受外部条件阻塞：HTTP 429/403；凭据与采购信息不入库；最近真实通过仍为 `0.3.2` 8/8）。
